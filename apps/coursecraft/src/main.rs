//! `coursecraft`: the CourseCraft editor on the desktop (eframe/wgpu) or in the
//! browser (the same code compiled to wasm and served by trunk).

// No console window behind the app on Windows, in release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

pub mod ai;
#[cfg(not(target_arch = "wasm32"))]
pub mod kokoro_download;
#[cfg(not(target_arch = "wasm32"))]
pub mod kokoro_runtime;
#[cfg(not(target_arch = "wasm32"))]
pub mod kokoro_speech;
#[cfg(not(target_arch = "wasm32"))]
pub mod system_speech;
#[cfg(not(target_arch = "wasm32"))]
pub mod transcribe_runtime;

#[cfg(not(target_arch = "wasm32"))]
pub mod agents;
#[cfg(not(target_arch = "wasm32"))]
pub mod autosave;
#[cfg(not(target_arch = "wasm32"))]
pub mod clipboard_stash;
#[cfg(not(target_arch = "wasm32"))]
mod control_adapter;
#[cfg(not(target_arch = "wasm32"))]
pub mod crash;
#[cfg(not(target_arch = "wasm32"))]
mod desktop_app;
#[cfg(not(target_arch = "wasm32"))]
mod desktop_window;
#[cfg(not(target_arch = "wasm32"))]
mod dictionaries;
#[cfg(not(target_arch = "wasm32"))]
pub mod export;
#[cfg(not(target_arch = "wasm32"))]
pub mod files;
#[cfg(not(target_arch = "wasm32"))]
pub mod graphics;
mod import_rows;
#[cfg(not(target_arch = "wasm32"))]
pub mod paste_image;
pub mod player_bundle;
#[cfg(not(target_arch = "wasm32"))]
pub mod prefs;
#[cfg(not(target_arch = "wasm32"))]
pub mod preview_server;
pub mod publish;
#[cfg(not(target_arch = "wasm32"))]
pub mod recent_previews;
#[cfg(not(target_arch = "wasm32"))]
mod save_job;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod screenshot;
#[cfg(not(target_arch = "wasm32"))]
pub mod system_info;
#[cfg(not(target_arch = "wasm32"))]
pub mod template_library;
#[cfg(not(target_arch = "wasm32"))]
pub mod theme_library;
#[cfg(not(target_arch = "wasm32"))]
pub mod updates;
#[cfg(not(target_arch = "wasm32"))]
pub mod versions;
#[cfg(any(target_arch = "wasm32", test))]
mod wasm_app;
#[cfg(any(target_arch = "wasm32", test))]
pub mod web_autosave;
#[cfg(any(target_arch = "wasm32", test))]
pub mod web_state;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use control_adapter::EditorHostAdapter;
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) use control_adapter::{SaveKind, control_save_is_folder, save_kind};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use desktop_app::{
    AutosaveOutcome, ConflictPrompt, PendingAction, RestorePrompt, should_intercept_close,
    title_changed,
};
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) use desktop_app::{
    editor_viewport_builder, parse_launch_args, should_inject_bundled_player,
};
#[cfg(target_arch = "wasm32")]
pub(crate) use wasm_app::WebPublishJob;
#[cfg(test)]
pub(crate) use wasm_app::resolve_web_theme;
#[cfg(test)]
pub(crate) use wasm_app::should_prevent_browser_file_shortcut;

#[cfg(test)]
mod bughunt_m24_preview;
#[cfg(test)]
mod bughunt_m25_versions;
#[cfg(test)]
mod files_tests;
#[cfg(test)]
mod hunt0210_d_web_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod issue44_window_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod m110_s8_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod m27_files_ui_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod m98_window_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod save_job_tests;
#[cfg(test)]
mod tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod u16_shell_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[cfg(test)]
mod versions_tests;

#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

use coursecraft_ai::{AiReply, ChatRequest};
#[cfg(test)]
use coursecraft_course::Course;
use coursecraft_engine::Session;
#[cfg(target_arch = "wasm32")]
use coursecraft_ui_egui::EditorRequest;
use coursecraft_ui_egui::{AiPurpose, Editor};

#[cfg(not(target_arch = "wasm32"))]
use autosave::Autosaver;
#[cfg(not(target_arch = "wasm32"))]
use files::Project;
#[cfg(not(target_arch = "wasm32"))]
use prefs::Prefs;

/// The course a fresh launch opens behind the welcome screen: the Healthy Habits sample,
/// or a blank course with `--blank`.
#[cfg(test)]
pub(crate) fn initial_course(blank: bool) -> Course {
    initial_course_and_media(blank).0
}

/// [`initial_course`] with the media files the sample course uses.
pub(crate) fn initial_course_and_media(blank: bool) -> coursecraft_ui_egui::LoadedExample {
    let blank_course = || (Session::blank("Untitled course").course, Vec::new());
    if blank {
        return blank_course();
    }
    coursecraft_ui_egui::example_course_and_media(coursecraft_ui_egui::ExampleId::HealthyHabits)
        .unwrap_or_else(|_| blank_course())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) enum ScormImportJobError {
    Read(String),
    Import(coursecraft_scorm_import::ScormImportError),
}

pub(crate) struct EditorApp {
    pub(crate) editor: Editor,
    /// One background AI call at a time, on both desktop and web.
    pub(crate) ai: ai::AiClient,
    /// Editor `course_epoch` when the active course-bound AI request started.
    pub(crate) ai_course_epoch: Option<u64>,
    /// One background agent check or action at a time, on the desktop.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) agents: agents::AgentClient,
    /// Thumbnails of the recent courses, read in the background.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) recent_previews: recent_previews::RecentPreviews,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) project: Project,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) prefs: Prefs,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) config_dir: Option<PathBuf>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) autosaver: Autosaver,
    /// A background autosave receiver while one is running.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) autosave_rx: Option<std::sync::mpsc::Receiver<AutosaveOutcome>>,
    /// A manual save running on its worker thread, behind the "Saving…" dialog.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) active_save: Option<save_job::ActiveSave>,
    /// Monotonically incremented on manual Save, Save As, Save Folder, Open, New,
    /// and autosaver resets so an in-flight background autosave never commits
    /// after a newer explicit user action.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) save_epoch: std::sync::Arc<std::sync::atomic::AtomicU64>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) pending_action: Option<PendingAction>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) restore_prompt: Option<RestorePrompt>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) error_modal: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) conflict_prompt: Option<ConflictPrompt>,
    /// The newest readable version of a project that would not open, offered
    /// by the error dialog.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) open_latest_offer: Option<PathBuf>,
    /// Set once the user confirmed leaving, so the next close request is not intercepted.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) allow_close: bool,
    /// Last window title sent to the viewport.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) last_title: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) control_server: Option<coursecraft_control::ControlServer>,
    /// The background publish while one is running.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) publish_worker: Option<publish::PublishWorker>,
    /// A background MP4 export receiver while one is running.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) export_rx: Option<std::sync::mpsc::Receiver<export::ExportUpdate>>,
    /// A video export waiting for the user to agree that the caption file
    /// already beside it is replaced.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) pending_caption_replace: Option<export::ExportMp4Job>,
    /// A background PDF or Word review export while one is running.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) export_review_rx: Option<std::sync::mpsc::Receiver<Result<PathBuf, String>>>,
    /// A background SCORM package import while one is running.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) scorm_import_job_rx: Option<
        std::sync::mpsc::Receiver<Result<coursecraft_scorm_import::Imported, ScormImportJobError>>,
    >,
    /// The system's screenshot picker, while it is open.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) screenshot_rx: Option<screenshot::Job>,
    /// Whether the system really has a picker, while a worker finds out.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) screenshot_probe_rx:
        Option<std::sync::mpsc::Receiver<coursecraft_ui_egui::ScreenshotSupport>>,
    /// A background scan of the computer's installed fonts, while one is running.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) system_fonts_rx: Option<
        std::sync::mpsc::Receiver<
            std::sync::Arc<coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontIndex>,
        >,
    >,
    /// A spelling dictionary being read, while one is.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) dictionary_rx: Option<dictionaries::Pending>,
    /// A background listing of the computer's installed voices, while one is running.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) system_voices_rx:
        Option<std::sync::mpsc::Receiver<Result<Vec<coursecraft_ui_egui::SystemVoice>, String>>>,
    /// The optional Kokoro voice: where its files live and its download.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) kokoro: kokoro_runtime::Runtime,
    /// Offline transcription models: downloads, the background worker and
    /// the warm model cache (desktop only).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) transcribe: transcribe_runtime::TranscribeRuntime,
    /// The cached installed font index found by the background scan.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) system_font_index: Option<
        std::sync::Arc<coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontIndex>,
    >,
    /// Last file written by a successful publish, for "Show in folder".
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) published_path: Option<PathBuf>,
    /// Last file written by a successful video or review export, for "Show in folder".
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) exported_path: Option<PathBuf>,
    /// Local HTTP server for "Open in browser" after a publish.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) preview_server: Option<preview_server::PreviewServer>,
    /// The Craft suite's update check, prompt and self-update (`craft_update`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) updates: updates::Runtime,
    /// A file returned by the export save dialog in tests instead of opening a dialog.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_export_path: Option<PathBuf>,
    /// A file returned by the audio picker in tests instead of opening a dialog.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_picked_audio: Option<PathBuf>,
    /// A file returned by the video picker in tests instead of opening a dialog.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_picked_video: Option<PathBuf>,
    /// Files returned by the media-library import picker in tests.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_picked_media_files: Option<Vec<PathBuf>>,
    /// A file returned by the media-library replace picker in tests.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_picked_media_file: Option<PathBuf>,
    /// Where Export Media saves in tests instead of opening a native dialog.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_export_media_path: Option<PathBuf>,
    /// Theme pack files being read and the library folder being listed.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) theme_packs: theme_library::Jobs,
    /// A file returned by Save As in tests instead of opening a native dialog.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_save_as_path: Option<PathBuf>,
    /// A folder returned by Save As Folder in tests instead of opening a native dialog.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_save_as_folder_path: Option<PathBuf>,
    /// A file returned by Open in tests instead of opening a native dialog.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_open_path: Option<PathBuf>,
    /// A folder returned by Open Folder in tests instead of opening a native dialog.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_open_folder_path: Option<PathBuf>,
    /// The egui context control requests repaint, so an idle editor still answers them.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) repaint_ctx: std::sync::Arc<std::sync::Mutex<Option<egui::Context>>>,
    #[cfg(target_arch = "wasm32")]
    pub(crate) import_tx: std::sync::mpsc::Sender<web_state::WebImportMsg>,
    #[cfg(target_arch = "wasm32")]
    pub(crate) import_rx: std::sync::mpsc::Receiver<web_state::WebImportMsg>,
    /// Chosen background audio bytes in the browser.
    #[cfg(target_arch = "wasm32")]
    pub(crate) background_audio_tx: std::sync::mpsc::Sender<(String, Vec<u8>)>,
    #[cfg(target_arch = "wasm32")]
    pub(crate) background_audio_rx: std::sync::mpsc::Receiver<(String, Vec<u8>)>,
    /// Chosen `.docx`, `.txt` or `.md` bytes in the browser.
    #[cfg(target_arch = "wasm32")]
    pub(crate) document_tx: std::sync::mpsc::Sender<(String, Vec<u8>)>,
    #[cfg(target_arch = "wasm32")]
    pub(crate) document_rx: std::sync::mpsc::Receiver<(String, Vec<u8>)>,
    /// Chosen `.ccplayer.json` preset bytes in the browser.
    #[cfg(target_arch = "wasm32")]
    pub(crate) player_preset_tx: std::sync::mpsc::Sender<(String, Vec<u8>)>,
    #[cfg(target_arch = "wasm32")]
    pub(crate) player_preset_rx: std::sync::mpsc::Receiver<(String, Vec<u8>)>,
    /// Chosen `.ccraft` or `course.json` bytes in the browser.
    #[cfg(target_arch = "wasm32")]
    pub(crate) project_open_tx: std::sync::mpsc::Sender<(String, Vec<u8>)>,
    #[cfg(target_arch = "wasm32")]
    pub(crate) project_open_rx: std::sync::mpsc::Receiver<(String, Vec<u8>)>,
    /// Chosen `.cctheme` bytes from "Open theme pack…" in the browser (never replaces a course).
    #[cfg(target_arch = "wasm32")]
    pub(crate) theme_pack_open_tx: std::sync::mpsc::Sender<Vec<u8>>,
    #[cfg(target_arch = "wasm32")]
    pub(crate) theme_pack_open_rx: std::sync::mpsc::Receiver<Vec<u8>>,
    /// Chosen `.pptx` bytes from File -> Import PowerPoint (already guarded for unsaved work).
    #[cfg(target_arch = "wasm32")]
    pub(crate) pptx_import_tx: std::sync::mpsc::Sender<(String, Vec<u8>)>,
    #[cfg(target_arch = "wasm32")]
    pub(crate) pptx_import_rx: std::sync::mpsc::Receiver<(String, Vec<u8>)>,
    /// Chosen SCORM package bytes from File -> Import SCORM Package (already guarded).
    #[cfg(target_arch = "wasm32")]
    pub(crate) scorm_import_tx: std::sync::mpsc::Sender<(String, Vec<u8>)>,
    #[cfg(target_arch = "wasm32")]
    pub(crate) scorm_import_rx: std::sync::mpsc::Receiver<(String, Vec<u8>)>,
    /// On-demand UI locale catalog fetches in the browser.
    #[cfg(target_arch = "wasm32")]
    pub(crate) catalog_tx: std::sync::mpsc::Sender<wasm_app::WebCatalogMessage>,
    #[cfg(target_arch = "wasm32")]
    pub(crate) catalog_rx: std::sync::mpsc::Receiver<wasm_app::WebCatalogMessage>,
    /// State machine tracking the current and pending web interface language.
    #[cfg(target_arch = "wasm32")]
    pub(crate) lang_state: wasm_app::WebLanguageState,
    /// Unsaved-changes guard and pending action for the web editor.
    #[cfg(target_arch = "wasm32")]
    pub(crate) web_unsaved: web_state::WebUnsavedState,
    /// Whether the web editor currently has unsaved changes (read by the `beforeunload` listener).
    #[cfg(target_arch = "wasm32")]
    pub(crate) web_dirty: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Autosave of this tab in the browser's storage.
    #[cfg(target_arch = "wasm32")]
    pub(crate) web_autosave: web_autosave::WebAutosave,
    #[cfg(target_arch = "wasm32")]
    pub(crate) autosave_tx: std::sync::mpsc::Sender<web_autosave::Msg>,
    #[cfg(target_arch = "wasm32")]
    pub(crate) autosave_rx: std::sync::mpsc::Receiver<web_autosave::Msg>,
    /// Active frame-chunked web publish job.
    #[cfg(target_arch = "wasm32")]
    pub(crate) web_publish: Option<WebPublishJob>,
    /// Last finished tutorial ids persisted to browser local storage.
    #[cfg(target_arch = "wasm32")]
    pub(crate) web_tutorials_done: Vec<String>,
}

/// Title of the window (or browser tab): the project's name, `*` while it has unsaved
/// changes, then the app's name.
pub(crate) fn window_title(name: &str, dirty: bool) -> String {
    format!(
        "{} - CourseCraft",
        coursecraft_ui_egui::marked_title(name, dirty)
    )
}

/// Turn a chosen document file's bytes into text for Course from Document.
///
/// A `.docx` is read by `coursecraft-pptx`; a `.txt` or `.md` must be UTF-8.
fn document_text_from_bytes(name: &str, bytes: &[u8]) -> Result<String, String> {
    if name.to_ascii_lowercase().ends_with(".docx") {
        return coursecraft_pptx::docx_to_text(bytes)
            .map_err(|error| format!("Couldn't read the Word document: {error}"));
    }
    let text =
        String::from_utf8(bytes.to_vec()).map_err(|_| "The file isn't UTF-8 text.".to_string())?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
}

/// How many changed files the conflict dialog names before it says "and N more".
#[cfg(any(not(target_arch = "wasm32"), test))]
const CONFLICT_FILES_SHOWN: usize = 8;

/// The sentence in the conflict dialog for a folder project, naming the files
/// that changed outside the app.
#[cfg(any(not(target_arch = "wasm32"), test))]
pub(crate) fn changed_files_message(name: &str, files: &[String]) -> String {
    use coursecraft_ui_egui::i18n::{ltr, translate_with};
    let shown: Vec<&str> = files
        .iter()
        .take(CONFLICT_FILES_SHOWN)
        .map(String::as_str)
        .collect();
    let more = files.len().saturating_sub(shown.len());
    let list = coursecraft_ui_egui::i18n::join_list_str(&shown);
    if more > 0 {
        let more_text = coursecraft_ui_egui::i18n::trn_count(more, "{n} more", "{n} more");
        translate_with(
            "These files in {name} were changed by another app or computer: {list} and {more}. Overwrite them with what you have here, or keep both by saving a copy.",
            &[("name", &ltr(name)), ("list", &list), ("more", &more_text)],
        )
    } else {
        translate_with(
            "These files in {name} were changed by another app or computer: {list}. Overwrite them with what you have here, or keep both by saving a copy.",
            &[("name", &ltr(name)), ("list", &list)],
        )
    }
}

impl EditorApp {
    /// Store the chosen AI source without touching the endpoint values.
    #[cfg(not(target_arch = "wasm32"))]
    fn save_ai_source(&mut self, source: coursecraft_ai::AiSource) {
        match self.prefs.ai.as_mut() {
            Some(ai) => ai.source = source,
            None if source.is_agent() => {
                self.prefs.ai = Some(prefs::AiPrefs {
                    source,
                    ..prefs::AiPrefs::default()
                });
            }
            None => {}
        }
        if let Some(ref dir) = self.config_dir {
            let _ = prefs::save_prefs(dir, &self.prefs);
        }
    }

    fn record_ai_epoch(&mut self, purpose: &AiPurpose) {
        self.ai_course_epoch = if purpose.is_course_bound() {
            Some(self.editor.course_epoch())
        } else {
            None
        };
    }

    /// Cancel any in-flight course-bound AI request started on an earlier course epoch.
    fn cancel_stale_ai(&mut self) -> bool {
        if let Some(ep) = self.ai_course_epoch
            && ep != self.editor.course_epoch()
        {
            self.ai.cancel();
            self.ai_course_epoch = None;
            return true;
        }
        false
    }

    /// Start a background AI call with the current dialog settings.
    fn start_ai(&mut self, purpose: AiPurpose, request: ChatRequest, ctx: &egui::Context) {
        self.cancel_stale_ai();
        let now = ctx.input(|input| input.time);
        #[cfg(not(target_arch = "wasm32"))]
        let source = self.editor.ui.ai.source;
        #[cfg(not(target_arch = "wasm32"))]
        if source.is_agent() {
            let host: std::sync::Arc<dyn agents::AgentHost> =
                std::sync::Arc::new(agents::SystemAgentHost);
            let env = agents::AgentEnv::from_system(self.editor.agent_exe_path.clone());
            let repaint_ctx = ctx.clone();
            match self.ai.begin_agent(
                purpose.clone(),
                source,
                &request,
                now,
                host,
                env,
                move || {
                    repaint_ctx.request_repaint();
                },
            ) {
                Ok(()) => self.record_ai_epoch(&purpose),
                Err(message) => self.editor.set_ai_result(purpose, Err(message)),
            }
            return;
        }
        let config = self.editor.ui.ai.config.clone();
        let repaint_ctx = ctx.clone();
        match self
            .ai
            .begin(purpose.clone(), &config, &request, now, move || {
                repaint_ctx.request_repaint();
            }) {
            Ok(()) => self.record_ai_epoch(&purpose),
            Err(message) => self.editor.set_ai_result(purpose, Err(message)),
        }
    }

    /// Start a speech-to-text call with a media file's raw bytes.
    fn start_ai_transcription(
        &mut self,
        purpose: AiPurpose,
        model: String,
        file_name: String,
        bytes: Vec<u8>,
        ctx: &egui::Context,
    ) {
        self.cancel_stale_ai();
        let now = ctx.input(|input| input.time);
        let config = self.editor.ui.ai.config.clone();
        let repaint_ctx = ctx.clone();
        match self.ai.begin_transcription(
            purpose.clone(),
            &config,
            &model,
            &file_name,
            &bytes,
            now,
            move || {
                repaint_ctx.request_repaint();
            },
        ) {
            Ok(()) => self.record_ai_epoch(&purpose),
            Err(message) => self.editor.set_audio_result(purpose, Err(message)),
        }
    }

    /// Start a text-to-speech call.
    fn start_ai_speech(
        &mut self,
        purpose: AiPurpose,
        model: String,
        voice: String,
        text: String,
        ctx: &egui::Context,
    ) {
        self.cancel_stale_ai();
        let now = ctx.input(|input| input.time);
        let config = self.editor.ui.ai.config.clone();
        let repaint_ctx = ctx.clone();
        match self.ai.begin_speech(
            purpose.clone(),
            &config,
            &model,
            &voice,
            &text,
            now,
            move || {
                repaint_ctx.request_repaint();
            },
        ) {
            Ok(()) => self.record_ai_epoch(&purpose),
            Err(message) => self.editor.set_audio_result(purpose, Err(message)),
        }
    }

    /// Start an ElevenLabs text-to-speech call with the window's settings.
    fn start_elevenlabs_speech(&mut self, purpose: AiPurpose, text: String, ctx: &egui::Context) {
        self.cancel_stale_ai();
        let now = ctx.input(|input| input.time);
        let config = self.editor.ui.elevenlabs.config.clone();
        let max_chars = self.editor.ui.elevenlabs.max_chars();
        let repaint_ctx = ctx.clone();
        match self.ai.begin_elevenlabs_speech(
            purpose.clone(),
            &config,
            &text,
            max_chars,
            now,
            move || {
                repaint_ctx.request_repaint();
            },
        ) {
            Ok(()) => self.record_ai_epoch(&purpose),
            Err(message) => self.editor.set_audio_result(purpose, Err(message)),
        }
    }

    /// Start one page of ElevenLabs voices.
    fn start_elevenlabs_voices(
        &mut self,
        purpose: AiPurpose,
        page_token: Option<String>,
        ctx: &egui::Context,
    ) {
        self.cancel_stale_ai();
        let now = ctx.input(|input| input.time);
        let config = self.editor.ui.elevenlabs.config.clone();
        let repaint_ctx = ctx.clone();
        match self.ai.begin_elevenlabs_voices(
            purpose.clone(),
            &config,
            page_token.as_deref(),
            now,
            move || {
                repaint_ctx.request_repaint();
            },
        ) {
            Ok(()) => self.record_ai_epoch(&purpose),
            Err(message) => self.editor.set_elevenlabs_result(purpose, Err(message)),
        }
    }

    /// Start an ElevenLabs voice lookup.
    fn start_elevenlabs_voice(
        &mut self,
        purpose: AiPurpose,
        voice_id: String,
        ctx: &egui::Context,
    ) {
        self.cancel_stale_ai();
        let now = ctx.input(|input| input.time);
        let config = self.editor.ui.elevenlabs.config.clone();
        let repaint_ctx = ctx.clone();
        match self
            .ai
            .begin_elevenlabs_voice(purpose.clone(), &config, &voice_id, now, move || {
                repaint_ctx.request_repaint();
            }) {
            Ok(()) => self.record_ai_epoch(&purpose),
            Err(message) => self.editor.set_elevenlabs_result(purpose, Err(message)),
        }
    }

    /// Start the ElevenLabs model list.
    fn start_elevenlabs_models(&mut self, purpose: AiPurpose, ctx: &egui::Context) {
        self.cancel_stale_ai();
        let now = ctx.input(|input| input.time);
        let config = self.editor.ui.elevenlabs.config.clone();
        let repaint_ctx = ctx.clone();
        match self
            .ai
            .begin_elevenlabs_models(purpose.clone(), &config, now, move || {
                repaint_ctx.request_repaint();
            }) {
            Ok(()) => self.record_ai_epoch(&purpose),
            Err(message) => self.editor.set_elevenlabs_result(purpose, Err(message)),
        }
    }

    /// Drain finished Kokoro chunk WAVs into the speech dialog while it is
    /// still running.
    pub(crate) fn drain_kokoro_preview_chunks(&mut self, ctx: &egui::Context) {
        let chunks = self.ai.take_kokoro_preview_chunks();
        if !chunks.is_empty() {
            for bytes in chunks {
                self.editor.queue_speech_preview_chunk(bytes);
            }
            ctx.request_repaint();
        }
    }

    /// Hand a finished AI call back to the dialog, and keep polling until it
    /// arrives or the timeout drops it.
    fn poll_ai(&mut self, ctx: &egui::Context) {
        if self.cancel_stale_ai() {
            return;
        }
        let now = ctx.input(|input| input.time);
        if let Some((purpose, result)) = self.ai.poll(now) {
            let epoch_mismatch = purpose.is_course_bound()
                && self.ai_course_epoch != Some(self.editor.course_epoch());
            self.ai_course_epoch = None;
            if epoch_mismatch {
                self.ai.clear_kokoro_preview();
                return;
            }
            match purpose {
                AiPurpose::Speech { .. } => {
                    if result.is_ok() {
                        // Drain any final chunk WAVs before transitioning the
                        // dialog from Running to Ready so the last chunk (or
                        // single-chunk narration) is never dropped.
                        self.drain_kokoro_preview_chunks(ctx);
                    } else {
                        self.ai.clear_kokoro_preview();
                    }
                    self.editor.set_audio_result(purpose, result);
                }
                AiPurpose::Captions { .. } => {
                    self.editor.set_audio_result(purpose, result);
                }
                AiPurpose::ElevenLabsVoices { .. }
                | AiPurpose::ElevenLabsModels
                | AiPurpose::ElevenLabsVoiceLookup => {
                    self.editor.set_elevenlabs_result(purpose, result);
                }
                _ => {
                    let chat = match result {
                        Ok(AiReply::Chat(reply)) => Ok(reply),
                        Ok(_) => Err("The endpoint returned the wrong kind of answer.".to_string()),
                        Err(message) => Err(message),
                    };
                    self.editor.set_ai_result(purpose, chat);
                }
            }
        }
        if self.ai.is_pending() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    /// Put a chosen document's text into the Course from Document window.
    fn apply_document_file(&mut self, name: &str, bytes: &[u8]) {
        match document_text_from_bytes(name, bytes) {
            Ok(text) => self.editor.set_document_text(text),
            Err(message) => self
                .editor
                .set_document_error(format!("Couldn't open {name}. {message}")),
        }
    }

    /// Read a Storyline `.story` project and open it as a new, unsaved course.
    #[cfg(not(target_arch = "wasm32"))]
    fn import_story_file(&mut self, path: &Path) {
        let title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported course");
        match std::fs::read(path) {
            Ok(bytes) => self.finish_import_story(&bytes, title),
            Err(e) => {
                let msg = format!("Failed to read Storyline project: {e}");
                self.editor.ui.last_error = Some((msg.clone(), self.editor.ui.current_time));
                self.editor.ui.error_history.push(msg);
            }
        }
    }

    /// The installed fonts: the background scan's index, or a scan now when it has not
    /// finished (waiting for a running background scan, else scanning now; the result is
    /// handed to the editor and kept, so it is never scanned twice), so an import never
    /// adds a stand-in for a font this computer has.
    #[cfg(not(target_arch = "wasm32"))]
    fn installed_font_index(
        &mut self,
    ) -> std::sync::Arc<coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontIndex> {
        if let Some(index) = &self.system_font_index {
            return std::sync::Arc::clone(index);
        }
        // A background scan is running: wait for it rather than scan twice.
        let index = self
            .system_fonts_rx
            .take()
            .and_then(|rx| rx.recv_timeout(std::time::Duration::from_secs(60)).ok())
            .unwrap_or_else(|| {
                std::sync::Arc::new(
                    coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontIndex::scan_default(),
                )
            });
        self.install_system_fonts(std::sync::Arc::clone(&index));
        index
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn finish_import_story(&mut self, bytes: &[u8], title: &str) {
        match coursecraft_story::import_story(bytes, title) {
            Ok(mut imported) => {
                // Open-licence stand-ins for the fonts this computer does not have.
                let index = self.installed_font_index();
                imported.report.fonts = Some(coursecraft_open_fonts::attach(
                    &mut imported.course,
                    &mut imported.media,
                    &|name| index.has_family(name),
                ));
                self.editor.replace_course(imported.course);
                self.editor.set_media(into_arc_media(imported.media));
                self.project = Project::new(self.editor.session.revision);
                // Not saved yet: closing prompts, and Save asks where to write the .ccraft.
                self.project.saved_revision = u64::MAX;
                self.reset_autosaver();
                import_rows::show_story(&mut self.editor, imported.report);
            }
            Err(e) => {
                let msg = format!("Failed to import Storyline project: {e}");
                self.editor.ui.last_error = Some((msg.clone(), self.editor.ui.current_time));
                self.editor.ui.error_history.push(msg);
            }
        }
    }

    /// Apply the outcome of a SCORM package import on the UI thread.
    fn apply_import_scorm(&mut self, imported: Result<coursecraft_scorm_import::Imported, String>) {
        match imported {
            Ok(imported) => {
                self.editor.replace_course(imported.course);
                self.editor.set_media(into_arc_media(imported.media));
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.project = Project::new(self.editor.session.revision);
                    // Not saved yet: closing prompts, and Save asks where to write the .ccraft.
                    self.project.saved_revision = u64::MAX;
                    self.reset_autosaver();
                    self.editor
                        .set_status(coursecraft_ui_egui::tl!("SCORM package imported."));
                }
                #[cfg(target_arch = "wasm32")]
                self.web_unsaved.mark_dirty_after_import();
                import_rows::show_scorm(&mut self.editor, imported.report);
            }
            Err(msg) => {
                self.editor.ui.last_error = Some((msg.clone(), self.editor.ui.current_time));
                self.editor.ui.error_history.push(msg);
            }
        }
    }

    /// Import SCORM package bytes as a new, unsaved course and show the report.
    #[cfg(target_arch = "wasm32")]
    fn finish_import_scorm(&mut self, bytes: &[u8], title: &str) {
        // The browser build has far less memory: the inflated package and the media kept are
        // each held to 512 MiB, one file to 256 MiB.
        let imported = coursecraft_scorm_import::import_scorm_with_limits(
            bytes,
            title,
            coursecraft_scorm_import::Limits {
                max_total_bytes: 512 * 1024 * 1024,
                max_part_bytes: 256 * 1024 * 1024,
                ..coursecraft_scorm_import::Limits::default()
            },
        )
        .map_err(|e| {
            coursecraft_ui_egui::i18n::translate_with(
                "Failed to import SCORM package: {error}",
                &[("error", &e.to_string())],
            )
        });
        self.apply_import_scorm(imported);
    }

    fn finish_import_pptx(&mut self, bytes: &[u8], title: &str) {
        match coursecraft_pptx::import_pptx(bytes, title) {
            Ok(mut imported) => {
                // One installed-font index for the missing list and the stand-ins. Open-licence
                // stand-ins for the fonts this computer does not have; the browser build
                // carries no font files and the report says so.
                #[cfg(not(target_arch = "wasm32"))]
                let index = self.installed_font_index();
                #[cfg(not(target_arch = "wasm32"))]
                let is_installed = |name: &str| index.has_family(name);
                #[cfg(not(target_arch = "wasm32"))]
                imported.report.filter_installed_fonts(is_installed);
                #[cfg(target_arch = "wasm32")]
                let is_installed = |_: &str| false;
                let added = coursecraft_open_fonts::attach(
                    &mut imported.course,
                    &mut imported.media,
                    &is_installed,
                );
                imported.report.apply_open_fonts(&added);
                self.editor.replace_course(imported.course);
                let media_arc = into_arc_media(imported.media);
                self.editor.set_media(media_arc);
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.project = Project::new(self.editor.session.revision);
                    // Mark dirty so closing prompts to save
                    self.project.saved_revision = u64::MAX;
                    self.reset_autosaver();
                }
                #[cfg(target_arch = "wasm32")]
                self.web_unsaved.mark_dirty_after_import();
                import_rows::show_pptx(&mut self.editor, imported.report);
            }
            Err(e) => {
                let msg = format!("Failed to import PowerPoint: {e}");
                self.editor.ui.last_error = Some((msg.clone(), self.editor.ui.current_time));
                self.editor.ui.error_history.push(msg);
            }
        }
    }
}

impl eframe::App for EditorApp {
    /// The window is closing for good: a ready update's helper starts now and installs it once
    /// the process has exited.
    #[cfg(not(target_arch = "wasm32"))]
    fn on_exit(&mut self) {
        // The files below are small: past this time something is stuck, and a process left
        // without a window cannot be closed by the person nor replaced by an installer.
        desktop_app::end_process_after(std::time::Duration::from_secs(30));
        self.theme_packs.wait_for_writes();
        self.save_prefs();
        // A normal close leaves no untitled autosave of this window behind.
        if let Some(dir) = self.config_dir.as_deref() {
            autosave::delete_untitled_autosave(&autosave::autosave_path_for_project(None, dir));
        }
        self.updates.start_pending_update();
        // All is stored. A sound, camera or graphics driver that does not let go must not
        // keep the process.
        desktop_app::end_process_after(std::time::Duration::from_secs(5));
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        #[cfg(target_arch = "wasm32")]
        let _ = frame;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let pixels_per_point = ui.ctx().pixels_per_point();
            ui.ctx().input(|i| {
                desktop_window::track_frame(
                    &mut self.prefs.window,
                    i.viewport(),
                    frame.winit_window().map(std::sync::Arc::as_ref),
                    pixels_per_point,
                );
            });
        }
        self.show_app(ui);
    }
}

/// The full-window sign while files are dragged over the editor.
#[cfg(not(target_arch = "wasm32"))]
fn show_drop_overlay(ui: &egui::Ui) {
    let screen = ui.ctx().content_rect();
    let accent = ui.style().visuals.selection.stroke.color;
    egui::Area::new(egui::Id::unique("drop_import_overlay"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .interactable(false)
        .show(ui.ctx(), |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::hover());
            let painter = ui.painter_at(rect);
            painter.rect_filled(
                rect,
                0.0,
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, 96),
            );
            painter.rect_stroke(
                rect.shrink(16.0),
                8.0,
                egui::Stroke::new(2.0, accent),
                egui::StrokeKind::Inside,
            );
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                coursecraft_ui_egui::tl!("Drop to import"),
                egui::FontId::proportional(20.0),
                egui::Color32::WHITE,
            );
        });
}

#[cfg(not(target_arch = "wasm32"))]
impl EditorApp {
    /// Ask what to do with unsaved changes before the pending action.
    fn ask_unsaved_changes(&mut self, ctx: &egui::Context, esc: bool) {
        if self.pending_action.is_some() {
            let name = self.project.file_name_display();
            let title = coursecraft_ui_egui::i18n::translate_with(
                "Save changes to {name}?",
                &[("name", &coursecraft_ui_egui::i18n::ltr(&name))],
            );
            let answer = coursecraft_ui_egui::dialog::confirm_blocking(
                ctx,
                egui::Id::unique("unsaved_changes_modal"),
                &title,
                coursecraft_ui_egui::tl!("Your changes will be lost if you don't save them."),
                coursecraft_ui_egui::dialog::Actions::cancel_and(coursecraft_ui_egui::tl!("Save"))
                    .other(coursecraft_ui_egui::tl!("Don't Save")),
            );
            match answer {
                Some(coursecraft_ui_egui::dialog::Action::Primary) => {
                    // The action resumes when the save has finished.
                    let then = self.pending_action.clone();
                    if self.begin_save(then) {
                        self.pending_action = None;
                    }
                }
                Some(coursecraft_ui_egui::dialog::Action::Other(_)) => {
                    if let Some(action) = self.pending_action.take() {
                        self.execute_pending_action(action, ctx);
                    }
                }
                Some(coursecraft_ui_egui::dialog::Action::Cancel) => self.pending_action = None,
                None => {}
            }
            if esc {
                self.pending_action = None;
            }
        }
    }

    /// Ask when the file changed on disk since it was opened or saved.
    fn ask_changed_on_disk(&mut self, ctx: &egui::Context, esc: bool) {
        if let Some(prompt) = self.conflict_prompt.clone() {
            let name = self.project.file_name_display();
            let (title, message) = if prompt.files.is_empty() {
                (
                    coursecraft_ui_egui::tl!("This file changed since you opened it"),
                    coursecraft_ui_egui::i18n::translate_with(
                        "{name} was changed by another app or computer. Overwrite it with what you have here, or keep both by saving a copy.",
                        &[("name", &coursecraft_ui_egui::i18n::ltr(&name))],
                    ),
                )
            } else {
                (
                    coursecraft_ui_egui::tl!("This folder changed since you opened it"),
                    changed_files_message(&name, &prompt.files),
                )
            };
            let answer = coursecraft_ui_egui::dialog::confirm_blocking(
                ctx,
                egui::Id::unique("changed_on_disk_modal"),
                title,
                &message,
                coursecraft_ui_egui::dialog::Actions::cancel_and(coursecraft_ui_egui::tl!(
                    "Overwrite"
                ))
                .other(coursecraft_ui_egui::tl!("Save a copy")),
            );
            match answer {
                Some(coursecraft_ui_egui::dialog::Action::Primary) => {
                    self.start_save(true, prompt.then.clone(), None);
                }
                Some(coursecraft_ui_egui::dialog::Action::Other(_)) => {
                    if self.project.is_folder() {
                        self.begin_save_as_folder(prompt.then.clone());
                    } else {
                        self.begin_save_as(prompt.then.clone(), None);
                    }
                }
                _ => {}
            }
            if answer.is_some() || esc {
                self.conflict_prompt = None;
            }
        }
    }

    /// Offer the changes an earlier run did not save.
    fn ask_restore_autosave(&mut self, ctx: &egui::Context) {
        if let Some(prompt) = self.restore_prompt.clone() {
            let message = coursecraft_ui_egui::i18n::translate_with(
                "Restore unsaved changes from {time}?",
                &[("time", &coursecraft_ui_egui::i18n::ltr(&prompt.time_str))],
            );
            let answer = coursecraft_ui_egui::dialog::confirm_blocking(
                ctx,
                egui::Id::unique("restore_autosave_modal"),
                coursecraft_ui_egui::tl!("Restore unsaved changes?"),
                &message,
                coursecraft_ui_egui::dialog::Actions::new()
                    .other(coursecraft_ui_egui::tl!("Discard"))
                    .primary(coursecraft_ui_egui::tl!("Restore")),
            );
            match answer {
                Some(coursecraft_ui_egui::dialog::Action::Primary) => {
                    self.restore_autosave(&prompt);
                    self.restore_prompt = None;
                }
                Some(coursecraft_ui_egui::dialog::Action::Other(_)) => {
                    self.bump_save_epoch();
                    autosave::delete_untitled_autosave(&prompt.autosave_path);
                    autosave::delete_autosave(&prompt.autosave_path);
                    if let Some(ref file_path) = prompt.file_path {
                        self.finish_open(file_path, Some(file_path.clone()), false);
                    }
                    self.restore_prompt = None;
                }
                // Esc (or a click outside) closes the prompt like Discard does,
                // opening the saved file, but keeps the autosave on disk: a key
                // press alone never deletes unsaved work.
                Some(coursecraft_ui_egui::dialog::Action::Cancel) => {
                    self.restore_prompt = None;
                    if let Some(ref file_path) = prompt.file_path {
                        self.finish_open(file_path, Some(file_path.clone()), false);
                    }
                }
                None => {}
            }
        }
    }

    /// Show the error, with the file's latest version when there is one.
    fn show_error(&mut self, ctx: &egui::Context, esc: bool) {
        if let Some(ref msg) = self.error_modal.clone() {
            let mut actions = coursecraft_ui_egui::dialog::Actions::close();
            if self.open_latest_offer.is_some() {
                actions = actions.other(coursecraft_ui_egui::tl!("Open latest version"));
            }
            let answer = coursecraft_ui_egui::dialog::confirm_blocking(
                ctx,
                egui::Id::unique("error_modal"),
                coursecraft_ui_egui::tl!("Error"),
                msg,
                actions,
            );
            if answer.is_some() || esc {
                self.error_modal = None;
                let version = self.open_latest_offer.take();
                if matches!(answer, Some(coursecraft_ui_egui::dialog::Action::Other(_)))
                    && let Some(version) = version
                {
                    self.open_version_copy(&version);
                }
            }
        }
    }
}

impl EditorApp {
    fn show_app(&mut self, ui: &mut egui::Ui) {
        self.poll_ai(ui.ctx());
        #[cfg(not(target_arch = "wasm32"))]
        self.poll_agents(ui.ctx());

        #[cfg(not(target_arch = "wasm32"))]
        {
            // 1. Intercept window close requested
            let close_requested = ui.ctx().input(|i| i.viewport().close_requested());
            // A running manual save finishes first; its end resumes any close.
            if let Some(action) = self.poll_save() {
                // An edit made to the course during the save is asked about, never
                // dropped. Do not re-prompt for an open modal dialog draft that was
                // already warned about once before the save started.
                if self.project.is_dirty(&self.editor.session) {
                    self.pending_action = Some(action);
                } else {
                    self.execute_pending_action(action, ui.ctx());
                }
            }
            if close_requested && !self.is_saving() {
                self.editor.flush_pending_edits();
            }
            let needs_close_check = close_requested && !self.allow_close;
            if needs_close_check
                && should_intercept_close(
                    close_requested,
                    self.is_saving() || self.has_unsaved_work(),
                    self.allow_close,
                )
            {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if self.is_saving() {
                    self.close_after_save();
                } else if self.pending_action.is_none() {
                    self.pending_action = Some(PendingAction::CloseRequested);
                }
            }

            // 2. Periodic autosave (paused while a manual save runs)
            if !self.is_saving() {
                self.update_autosave(ui.ctx());
            }

            // 2a. Thumbnails of the recent courses on the start page
            self.recent_previews.update(&mut self.editor, ui.ctx());

            // 2b. Background publish results
            self.poll_publish(ui.ctx());
            self.poll_export(ui.ctx());
            self.poll_export_review(ui.ctx());
            self.poll_scorm_import(ui.ctx());
            self.poll_screenshot();
            #[cfg(not(target_arch = "wasm32"))]
            self.poll_theme_packs(ui.ctx());
            self.poll_system_fonts(ui.ctx());
            self.poll_system_voices();
            #[cfg(not(target_arch = "wasm32"))]
            self.poll_dictionary();
            #[cfg(not(target_arch = "wasm32"))]
            self.poll_kokoro(ui.ctx());
            #[cfg(not(target_arch = "wasm32"))]
            self.poll_transcribe(ui.ctx());
            self.updates.tick(ui.ctx());

            // 3. System theme synchronization
            let desired_mode = self.prefs.theme.resolve(ui.ctx());
            if coursecraft_ui_egui::coursecraft_render::theme_mode(ui.ctx()) != desired_mode {
                coursecraft_ui_egui::coursecraft_render::apply_style(ui.ctx(), desired_mode);
            }

            // 4. Update window title and status info
            let is_dirty = self.project.is_dirty(&self.editor.session);
            let name = self.project.file_name_display();
            let title = window_title(&name, is_dirty);
            if title_changed(&mut self.last_title, &title) {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Title(title));
            }
            self.editor.set_title_info(name, is_dirty);
            self.editor
                .set_project_has_file(self.project.path.is_some());
            coursecraft_ui_egui::preview::set_project_path(ui.ctx(), self.project.path.as_deref());
            self.editor.set_project_is_folder(self.project.is_folder());

            // 5. Sync coach marks preference if changed in editor
            if self.editor.coach_marks_done() != self.prefs.coach_marks_done {
                self.prefs.coach_marks_done = self.editor.coach_marks_done();
                if let Some(ref dir) = self.config_dir {
                    let _ = prefs::save_prefs(dir, &self.prefs);
                }
            }
            // 5b. Sync finished tutorials preference if changed in editor
            if self.editor.tutorials_done() != self.prefs.tutorials_done.as_slice() {
                self.prefs.tutorials_done = self.editor.tutorials_done().to_vec();
                if let Some(ref dir) = self.config_dir {
                    let _ = prefs::save_prefs(dir, &self.prefs);
                }
            }

            // 6. Poll control server
            if let Some(ref server) = self.control_server
                && !self.is_saving()
            {
                let mut host = EditorHostAdapter {
                    editor: &mut self.editor,
                    project: &mut self.project,
                    config_dir: self.config_dir.as_deref(),
                    prefs: &mut self.prefs,
                    save_epoch: &self.save_epoch,
                };
                if server.poll(&mut host) > 0 {
                    ui.ctx().request_repaint();
                }
            }
        }

        // The editor cannot be changed while a manual save runs.
        #[cfg(not(target_arch = "wasm32"))]
        if self.is_saving() {
            coursecraft_ui_egui::drop_editing_input(ui.ctx());
            ui.ctx().request_repaint();
        }

        // Insert a clipboard image before the editor UI consumes the frame's
        // input events; text and object paste stay with the editor UI.
        #[cfg(not(target_arch = "wasm32"))]
        paste_image::maybe_paste_image(ui.ctx(), &mut self.editor);

        #[cfg(not(target_arch = "wasm32"))]
        let shell_modal_esc = (self.pending_action.is_some()
            || self.conflict_prompt.is_some()
            || self.pending_caption_replace.is_some()
            || self.error_modal.is_some())
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));

        #[cfg(target_arch = "wasm32")]
        let web_modal_esc = {
            self.step_web_publish(ui.ctx());
            let is_dirty = self.web_unsaved.is_dirty(self.editor.session.revision);
            let name = self.web_unsaved.file_name_display().to_owned();
            wasm_app::set_tab_title(&window_title(&name, is_dirty));
            self.editor.set_title_info(name, is_dirty);
            (self.web_unsaved.pending.is_some() || self.web_unsaved.show_download_notice)
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        };

        // 4. Editor main UI
        let _requests = self.editor.show(ui);

        #[cfg(not(target_arch = "wasm32"))]
        {
            for req in _requests {
                self.handle_request(req, ui.ctx());
            }

            self.handle_dropped_files(ui.ctx());

            // The update prompt and the result of a requested check. An installation starts,
            // and a ready update asks the window to close, only while nothing is unsaved.
            let clean = !self.project.is_dirty(&self.editor.session);
            self.updates.show(ui.ctx(), clean);

            if ui.ctx().input(|i| !i.raw.hovered_files.is_empty()) {
                show_drop_overlay(ui);
            }

            self.ask_unsaved_changes(ui.ctx(), shell_modal_esc);
            self.ask_changed_on_disk(ui.ctx(), shell_modal_esc);
            self.ask_restore_autosave(ui.ctx());
            self.ask_replace_captions(ui.ctx(), shell_modal_esc);
            self.show_error(ui.ctx(), shell_modal_esc);

            // A manual save is running: nothing can be edited until it ends.
            if self.is_saving() {
                let mode = self.prefs.theme.resolve(ui.ctx());
                coursecraft_ui_egui::show_saving_modal(ui.ctx(), mode);
            }
        }

        #[cfg(target_arch = "wasm32")]
        {
            self.drain_web_channels();
            if self.editor.tutorials_done() != self.web_tutorials_done.as_slice() {
                self.web_tutorials_done = self.editor.tutorials_done().to_vec();
                wasm_app::persist_web_tutorials_done(&self.web_tutorials_done);
            }

            let dropped_files = ui.ctx().input(|i| i.raw.dropped_files.clone());
            for file in dropped_files {
                let tx = self.import_tx.clone();
                let ctx = ui.ctx().clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let path = file.path().to_path_buf();
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("media")
                        .to_string();
                    if let Ok(bytes) = file.bytes_async().await {
                        let _ = tx.send(web_state::WebImportMsg::File(name, bytes));
                        ctx.request_repaint();
                    }
                });
            }

            for req in _requests {
                let Some(req) = self.handle_web_theme_request(req, ui.ctx()) else {
                    continue;
                };
                if self.web_unsaved.pending.is_some()
                    && matches!(
                        req,
                        EditorRequest::New
                            | EditorRequest::Open
                            | EditorRequest::Save
                            | EditorRequest::SaveAs
                            | EditorRequest::OpenExample(_)
                            | EditorRequest::OpenTemplate(_)
                            | EditorRequest::StartTutorial(_)
                            | EditorRequest::PickPptx
                            | EditorRequest::PickScorm
                    )
                {
                    continue;
                }
                match req {
                    EditorRequest::PickImage => {
                        let tx = self.import_tx.clone();
                        let ctx = ui.ctx().clone();
                        wasm_bindgen_futures::spawn_local(async move {
                            let file = rfd::AsyncFileDialog::new()
                                .add_filter(
                                    coursecraft_ui_egui::tl!(
                                        "Images (*.png, *.jpg, *.jpeg, *.webp, *.gif, *.svg, *.emf, *.wmf)"
                                    ),
                                    &["png", "jpg", "jpeg", "webp", "gif", "svg", "emf", "wmf"],
                                )
                                .pick_file()
                                .await;
                            if let Some(file) = file {
                                let name = file.file_name();
                                let bytes = file.read().await;
                                let _ = tx.send(web_state::WebImportMsg::File(name, bytes));
                            } else {
                                let _ = tx.send(web_state::WebImportMsg::Cancelled);
                            }
                            ctx.request_repaint();
                        });
                    }
                    EditorRequest::PickStatePictures { slide, object } => {
                        let tx = self.import_tx.clone();
                        let ctx = ui.ctx().clone();
                        wasm_bindgen_futures::spawn_local(async move {
                            let files = rfd::AsyncFileDialog::new()
                                .add_filter(
                                    coursecraft_ui_egui::tl!(
                                        "Images (*.png, *.jpg, *.jpeg, *.webp, *.gif, *.svg, *.emf, *.wmf)"
                                    ),
                                    &["png", "jpg", "jpeg", "webp", "gif", "svg", "emf", "wmf"],
                                )
                                .pick_files()
                                .await;
                            if let Some(files) = files {
                                let mut loaded = Vec::with_capacity(files.len());
                                for file in files {
                                    let name = file.file_name();
                                    let bytes = file.read().await;
                                    loaded.push((name, bytes));
                                }
                                if !loaded.is_empty() {
                                    let _ = tx.send(web_state::WebImportMsg::StatePictures {
                                        slide,
                                        object,
                                        files: loaded,
                                    });
                                }
                            }
                            ctx.request_repaint();
                        });
                    }
                    EditorRequest::PickFonts => {
                        let tx = self.import_tx.clone();
                        let ctx = ui.ctx().clone();
                        wasm_bindgen_futures::spawn_local(async move {
                            let files = rfd::AsyncFileDialog::new()
                                .add_filter(
                                    coursecraft_ui_egui::tl!("Fonts (*.ttf, *.otf)"),
                                    &["ttf", "otf"],
                                )
                                .pick_files()
                                .await;
                            if let Some(files) = files {
                                for file in files {
                                    let name = file.file_name();
                                    let bytes = file.read().await;
                                    let _ = tx.send(web_state::WebImportMsg::File(name, bytes));
                                }
                                ctx.request_repaint();
                            }
                        });
                    }
                    EditorRequest::PickAudio => {
                        let tx = self.import_tx.clone();
                        let ctx = ui.ctx().clone();
                        wasm_bindgen_futures::spawn_local(async move {
                            let file = rfd::AsyncFileDialog::new()
                                .add_filter(
                                    coursecraft_ui_egui::tl!("Audio (*.mp3, *.wav, *.ogg, *.m4a)"),
                                    &["mp3", "wav", "ogg", "m4a"],
                                )
                                .pick_file()
                                .await;
                            if let Some(file) = file {
                                let name = file.file_name();
                                let bytes = file.read().await;
                                let _ = tx.send(web_state::WebImportMsg::File(name, bytes));
                            } else {
                                let _ = tx.send(web_state::WebImportMsg::Cancelled);
                            }
                            ctx.request_repaint();
                        });
                    }
                    EditorRequest::PickBackgroundAudio => {
                        let tx = self.background_audio_tx.clone();
                        let ctx = ui.ctx().clone();
                        wasm_bindgen_futures::spawn_local(async move {
                            let file = rfd::AsyncFileDialog::new()
                                .add_filter(
                                    coursecraft_ui_egui::tl!("Audio (*.mp3, *.wav, *.ogg, *.m4a)"),
                                    &["mp3", "wav", "ogg", "m4a"],
                                )
                                .pick_file()
                                .await;
                            if let Some(file) = file {
                                let name = file.file_name();
                                let bytes = file.read().await;
                                let _ = tx.send((name, bytes));
                                ctx.request_repaint();
                            }
                        });
                    }
                    EditorRequest::ImportPlayerSettings => {
                        self.pick_player_preset_web(ui.ctx());
                    }
                    EditorRequest::PickVideo => {
                        let tx = self.import_tx.clone();
                        let ctx = ui.ctx().clone();
                        wasm_bindgen_futures::spawn_local(async move {
                            let file = rfd::AsyncFileDialog::new()
                                .add_filter(
                                    coursecraft_ui_egui::tl!("Video (*.mp4, *.webm, *.mov, *.m4v)"),
                                    &coursecraft_ui_egui::VIDEO_IMPORT_EXTENSIONS,
                                )
                                .pick_file()
                                .await;
                            if let Some(file) = file {
                                let name = file.file_name();
                                let bytes = file.read().await;
                                let _ = tx.send(web_state::WebImportMsg::File(name, bytes));
                            } else {
                                let _ = tx.send(web_state::WebImportMsg::Cancelled);
                            }
                            ctx.request_repaint();
                        });
                    }
                    EditorRequest::PickLottie => {
                        let tx = self.import_tx.clone();
                        let ctx = ui.ctx().clone();
                        wasm_bindgen_futures::spawn_local(async move {
                            let file = rfd::AsyncFileDialog::new()
                                .add_filter(
                                    coursecraft_ui_egui::tl!("Lottie (*.json, *.lottie)"),
                                    &["json", "lottie"],
                                )
                                .pick_file()
                                .await;
                            if let Some(file) = file {
                                let name = file.file_name();
                                let bytes = file.read().await;
                                let _ = tx.send(web_state::WebImportMsg::File(name, bytes));
                            } else {
                                let _ = tx.send(web_state::WebImportMsg::Cancelled);
                            }
                            ctx.request_repaint();
                        });
                    }
                    EditorRequest::PickPptx => {
                        self.guard_web_unsaved(web_state::WebPendingAction::ImportPptx, ui.ctx());
                    }
                    EditorRequest::PickScorm => {
                        self.guard_web_unsaved(web_state::WebPendingAction::ImportScorm, ui.ctx());
                    }
                    EditorRequest::PickDocument => {
                        let tx = self.document_tx.clone();
                        let ctx = ui.ctx().clone();
                        wasm_bindgen_futures::spawn_local(async move {
                            let file = rfd::AsyncFileDialog::new()
                                .add_filter(
                                    coursecraft_ui_egui::tl!("Documents (*.docx, *.txt, *.md)"),
                                    &["docx", "txt", "md"],
                                )
                                .pick_file()
                                .await;
                            if let Some(file) = file {
                                let name = file.file_name();
                                let bytes = file.read().await;
                                let _ = tx.send((name, bytes));
                                ctx.request_repaint();
                            }
                        });
                    }
                    EditorRequest::SetLanguage(setting) => {
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            self.editor.set_language(&setting);
                        }
                        #[cfg(target_arch = "wasm32")]
                        {
                            let previous = self.editor.language.clone();
                            let lang = coursecraft_ui_egui::i18n::resolve(&setting);
                            let code = coursecraft_ui_egui::i18n::I18N.code(lang).to_owned();
                            let loaded = coursecraft_ui_egui::i18n::is_catalog_loaded(&code);
                            match self.lang_state.request(&setting, &code, loaded) {
                                wasm_app::WebLanguageAction::ApplyNow { setting } => {
                                    self.editor.set_language(&setting);
                                    wasm_app::persist_web_language(&self.editor.language);
                                }
                                wasm_app::WebLanguageAction::Fetch(req) => {
                                    wasm_app::fetch_ui_catalog(
                                        ui.ctx().clone(),
                                        req,
                                        previous,
                                        self.catalog_tx.clone(),
                                    );
                                }
                            }
                        }
                        ui.ctx().request_repaint();
                    }
                    EditorRequest::SetTheme(theme_pref) => {
                        self.editor.set_theme_pref(theme_pref);
                        let mode = theme_pref.resolve(ui.ctx());
                        coursecraft_ui_egui::coursecraft_render::apply_style(ui.ctx(), mode);
                    }
                    EditorRequest::New => {
                        self.guard_web_unsaved(web_state::WebPendingAction::New, ui.ctx());
                    }
                    EditorRequest::OpenExample(id) => {
                        self.guard_web_unsaved(
                            web_state::WebPendingAction::OpenExample(id),
                            ui.ctx(),
                        );
                    }
                    EditorRequest::OpenTemplate(id) => {
                        self.guard_web_unsaved(
                            web_state::WebPendingAction::OpenTemplate(id),
                            ui.ctx(),
                        );
                    }
                    EditorRequest::StartTutorial(id) => {
                        if let Some(lesson) = coursecraft_ui_egui::tutorials::find_lesson(&id) {
                            self.guard_web_unsaved(
                                web_state::WebPendingAction::StartTutorial(lesson.id),
                                ui.ctx(),
                            );
                        }
                    }
                    EditorRequest::AiChat { purpose, request } => {
                        self.start_ai(purpose, request, ui.ctx());
                    }
                    EditorRequest::AiTranscribe {
                        purpose,
                        model,
                        file_name,
                        bytes,
                    } => {
                        self.start_ai_transcription(purpose, model, file_name, bytes, ui.ctx());
                    }
                    EditorRequest::AiSpeech {
                        purpose,
                        model,
                        voice,
                        text,
                    } => {
                        self.start_ai_speech(purpose, model, voice, text, ui.ctx());
                    }
                    EditorRequest::ElevenLabsSpeech { purpose, text } => {
                        self.start_elevenlabs_speech(purpose, text, ui.ctx());
                    }
                    // The browser cannot save system speech to a file, and the
                    // window does not offer the source there.
                    EditorRequest::ListSystemVoices => {
                        self.editor.set_system_voices_result(Err(
                            "Not available in the web editor.".to_string(),
                        ));
                    }
                    EditorRequest::SpeakWithSystemVoice { purpose, .. } => {
                        self.editor.set_audio_result(
                            purpose,
                            Err("Not available in the web editor.".to_string()),
                        );
                    }
                    EditorRequest::SaveSystemVoice(_) => {}
                    // The Kokoro voice is a desktop download; the window does not
                    // offer it in the browser.
                    EditorRequest::KokoroCheck
                    | EditorRequest::KokoroDownload
                    | EditorRequest::KokoroCancelDownload
                    | EditorRequest::KokoroRemove
                    | EditorRequest::SaveKokoroSettings { .. } => {}
                    EditorRequest::SpeakWithKokoro { purpose, .. } => {
                        self.editor.set_audio_result(
                            purpose,
                            Err("Not available in the web editor.".to_string()),
                        );
                    }
                    // Offline transcription is desktop only; the web editor
                    // never offers it, and these requests are no-ops here.
                    EditorRequest::TranscribeCheckModels
                    | EditorRequest::TranscribeDownloadModel { .. }
                    | EditorRequest::TranscribeCancelDownload { .. }
                    | EditorRequest::TranscribeRemoveModel { .. }
                    | EditorRequest::SetDefaultTranscribeModel(_)
                    | EditorRequest::TranscribeClip { .. }
                    | EditorRequest::CancelTranscribeClip => {}
                    EditorRequest::ElevenLabsVoices {
                        purpose,
                        page_token,
                    } => {
                        self.start_elevenlabs_voices(purpose, page_token, ui.ctx());
                    }
                    EditorRequest::ElevenLabsModels { purpose } => {
                        self.start_elevenlabs_models(purpose, ui.ctx());
                    }
                    EditorRequest::ElevenLabsVoiceLookup { purpose, voice_id } => {
                        self.start_elevenlabs_voice(purpose, voice_id, ui.ctx());
                    }
                    EditorRequest::CancelAi(purpose) => {
                        self.ai.cancel();
                        self.ai_course_epoch = None;
                        self.editor.set_ai_cancelled(purpose);
                    }
                    EditorRequest::SaveAiConfig(_)
                    | EditorRequest::SaveAiSource(_)
                    | EditorRequest::SaveElevenLabs(_) => {}
                    EditorRequest::AgentDetect | EditorRequest::AgentAction { .. } => {}
                    EditorRequest::ListSystemFonts => {
                        self.editor.ui.system_fonts = Some(Vec::new());
                    }
                    EditorRequest::AddSystemFont { .. }
                    | EditorRequest::AddWeightedSystemFont { .. } => {}
                    EditorRequest::Open => {
                        self.guard_web_unsaved(web_state::WebPendingAction::Open, ui.ctx());
                    }
                    EditorRequest::Save | EditorRequest::SaveAs => {
                        self.perform_web_save();
                    }
                    EditorRequest::Publish { standard, scope } => {
                        if self.web_publish.is_none() {
                            self.editor.set_publish_busy();
                            self.web_publish = Some(WebPublishJob::Preparing { standard, scope });
                            ui.ctx().request_repaint();
                        }
                    }
                    EditorRequest::SaveImage {
                        png,
                        suggested_name,
                    } => {
                        let file_name = ensure_png_filename(&suggested_name);
                        match wasm_app::web_download_bytes(&file_name, &png, "image/png") {
                            Ok(()) => {
                                self.editor
                                    .set_status(coursecraft_ui_egui::i18n::translate_with(
                                        "Downloaded {name}",
                                        &[("name", &coursecraft_ui_egui::i18n::ltr(&file_name))],
                                    ))
                            }
                            Err(e) => {
                                self.editor
                                    .set_status(coursecraft_ui_egui::i18n::translate_with(
                                        "Couldn't download {name}: {error}",
                                        &[
                                            ("name", &coursecraft_ui_egui::i18n::ltr(&file_name)),
                                            ("error", &e),
                                        ],
                                    ))
                            }
                        }
                    }
                    EditorRequest::ExportMedia { src } => self.web_export_media(&src),
                    EditorRequest::SaveText { text, file_name } => {
                        let mime = if file_name.ends_with(".json") {
                            "application/json"
                        } else {
                            "text/markdown"
                        };
                        match wasm_app::web_download_bytes(&file_name, text.as_bytes(), mime) {
                            Ok(()) => {
                                self.editor
                                    .set_status(coursecraft_ui_egui::i18n::translate_with(
                                        "Downloaded {name}",
                                        &[("name", &coursecraft_ui_egui::i18n::ltr(&file_name))],
                                    ))
                            }
                            Err(e) => {
                                self.editor
                                    .set_status(coursecraft_ui_egui::i18n::translate_with(
                                        "Couldn't download {name}: {error}",
                                        &[
                                            ("name", &coursecraft_ui_egui::i18n::ltr(&file_name)),
                                            ("error", &e.to_string()),
                                        ],
                                    ))
                            }
                        }
                    }
                    EditorRequest::SetPreviewDevice(device) => {
                        self.editor.set_preview_device(device);
                        wasm_app::persist_web_preview_device(device);
                    }
                    EditorRequest::SetPreviewSettings(settings) => {
                        wasm_app::persist_web_preview_settings(settings);
                    }
                    EditorRequest::SetPreferences {
                        autosave_minutes, ..
                    } => {
                        wasm_app::persist_web_autosave_minutes(autosave_minutes);
                    }
                    EditorRequest::DeleteBrowserAutosaves => {
                        self.web_autosave.confirm_clear = true;
                    }
                    EditorRequest::SetShowOffSlideObjects(show) => {
                        wasm_app::persist_show_off_slide_objects(show);
                    }
                    EditorRequest::SetTimelineScale(scale) => {
                        wasm_app::persist_web_timeline_scale(scale);
                    }
                    EditorRequest::SetRecentCommands(_)
                    | EditorRequest::SetPreviewOnHover(_)
                    | EditorRequest::SetFlowArrows(_)
                    | EditorRequest::SetTextUnit(_) => {}
                    _ => {}
                }
            }

            // Unsaved changes confirmation modal
            if self.web_unsaved.pending.is_some() {
                let name = self.web_unsaved.file_name_display().to_owned();
                let title = coursecraft_ui_egui::i18n::translate_with(
                    "Save changes to {name}?",
                    &[("name", &coursecraft_ui_egui::i18n::ltr(&name))],
                );
                let answer = coursecraft_ui_egui::dialog::confirm_blocking(
                    ui.ctx(),
                    egui::Id::unique("web_unsaved_changes_modal"),
                    &title,
                    coursecraft_ui_egui::tl!("Your changes will be lost if you don't save them."),
                    coursecraft_ui_egui::dialog::Actions::cancel_and(coursecraft_ui_egui::tl!(
                        "Save"
                    ))
                    .other(coursecraft_ui_egui::tl!("Don't Save")),
                );
                match answer {
                    Some(coursecraft_ui_egui::dialog::Action::Primary) => {
                        if self.perform_web_save()
                            && let Some(action) = self.web_unsaved.take_pending()
                        {
                            self.execute_web_pending_action(action, ui.ctx());
                        }
                    }
                    Some(coursecraft_ui_egui::dialog::Action::Other(_)) => {
                        if let Some(action) = self.web_unsaved.take_pending() {
                            self.execute_web_pending_action(action, ui.ctx());
                        }
                    }
                    Some(coursecraft_ui_egui::dialog::Action::Cancel) => self.web_unsaved.cancel(),
                    None => {}
                }
                if web_modal_esc {
                    self.web_unsaved.cancel();
                }
            }

            // One-time browser download save notice
            if self.web_unsaved.show_download_notice {
                let answer = coursecraft_ui_egui::dialog::confirm_blocking(
                    ui.ctx(),
                    egui::Id::unique("web_download_save_notice_modal"),
                    coursecraft_ui_egui::tl!("Saved as a download"),
                    coursecraft_ui_egui::tl!(
                        "Saved as a download. In the browser, this downloaded .ccraft file is your only copy — keep it safe."
                    ),
                    coursecraft_ui_egui::dialog::Actions::new()
                        .primary(coursecraft_ui_egui::tl!("Got it")),
                );
                if answer.is_some() || web_modal_esc {
                    self.web_unsaved.dismiss_download_notice();
                    wasm_app::persist_web_save_notice_seen();
                }
            }

            self.ask_web_restore(ui.ctx());
            self.step_web_autosave(ui.ctx());

            // Sync after `editor.show`, imports, requests, and modal actions so
            // `beforeunload` sees the post-frame dirty state even when idle.
            let is_dirty = self.web_unsaved.is_dirty(self.editor.session.revision)
                || self.editor.has_unsaved_dialog_edits();
            let showing_welcome_without_course =
                self.editor.ui.show_welcome && !self.editor.ui.has_loaded_course;
            self.web_dirty.store(
                web_state::should_warn_before_unload(is_dirty, showing_welcome_without_course),
                std::sync::atomic::Ordering::Relaxed,
            );
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    desktop_app::run_main()
}

#[cfg(target_arch = "wasm32")]
fn main() {
    wasm_app::run_main();
}

pub(crate) fn into_arc_media(media: Vec<(String, Vec<u8>)>) -> Vec<(String, std::sync::Arc<[u8]>)> {
    media
        .into_iter()
        .map(|(k, v)| (k, std::sync::Arc::from(v)))
        .collect()
}

#[cfg(target_arch = "wasm32")]
impl EditorApp {
    /// The theme pack requests of the browser editor; others are handed back.
    fn handle_web_theme_request(
        &mut self,
        req: EditorRequest,
        ctx: &egui::Context,
    ) -> Option<EditorRequest> {
        match req {
            EditorRequest::PickThemePack => {
                let tx = self.theme_pack_open_tx.clone();
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let file = rfd::AsyncFileDialog::new()
                        .add_filter(
                            coursecraft_ui_egui::tl!("Theme pack (*.cctheme)"),
                            &["cctheme"],
                        )
                        .pick_file()
                        .await;
                    if let Some(file) = file {
                        let bytes = file.read().await;
                        let _ = tx.send(bytes);
                        ctx.request_repaint();
                    }
                });
                None
            }
            EditorRequest::SaveThemePack {
                file_name,
                bytes,
                target,
            } => {
                let result =
                    wasm_app::web_download_bytes(&file_name, &bytes, "application/octet-stream");
                if matches!(target, coursecraft_ui_egui::PackTarget::AddToLibrary { .. }) {
                    self.editor.theme_pack_added(result);
                } else {
                    self.editor.theme_pack_saved(result);
                }
                None
            }
            EditorRequest::NewCourseWithThemePack => {
                // Offered on the start page only, where no course is open yet.
                if !self.editor.has_loaded_course() {
                    self.execute_web_pending_action(web_state::WebPendingAction::New, ctx);
                    self.editor.apply_open_theme_pack();
                }
                None
            }
            // There is no library folder in the browser.
            EditorRequest::LoadThemePack { .. }
            | EditorRequest::ExportThemePack { .. }
            | EditorRequest::RenameThemePack { .. }
            | EditorRequest::DeleteThemePack { .. }
            | EditorRequest::ShowThemePack { .. }
            | EditorRequest::RefreshThemePacks => None,
            other => Some(other),
        }
    }

    /// Drain completed browser file-picker and drag-and-drop channels.
    fn drain_web_channels(&mut self) {
        while let Ok((name, bytes)) = self.project_open_rx.try_recv() {
            self.open_web_project_bytes(&name, &bytes);
        }

        while let Ok(bytes) = self.theme_pack_open_rx.try_recv() {
            web_state::open_web_theme_pack_bytes(&mut self.editor, &bytes);
        }

        while let Ok((name, bytes)) = self.pptx_import_rx.try_recv() {
            let title = std::path::Path::new(&name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Imported course");
            self.finish_import_pptx(&bytes, title);
        }

        while let Ok((name, bytes)) = self.scorm_import_rx.try_recv() {
            let title = std::path::Path::new(&name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Imported course");
            self.finish_import_scorm(&bytes, title);
        }

        while let Ok((name, bytes)) = self.document_rx.try_recv() {
            self.apply_document_file(&name, &bytes);
        }

        while let Ok((_name, bytes)) = self.player_preset_rx.try_recv() {
            self.apply_player_preset_bytes(bytes);
        }

        while let Ok((name, bytes)) = self.background_audio_rx.try_recv() {
            self.editor.import_background_audio(&name, &bytes);
        }

        while let Ok(msg) = self.catalog_rx.try_recv() {
            wasm_app::apply_web_catalog_message(
                &mut self.editor,
                &mut self.lang_state,
                msg,
                coursecraft_ui_egui::i18n::install_runtime_catalog,
                wasm_app::persist_web_language,
            );
        }

        while let Ok(msg) = self.import_rx.try_recv() {
            let Some((name, bytes)) = web_state::resolve_web_import_msg(&mut self.editor, msg)
            else {
                continue;
            };
            // A theme pack replaces nothing, so it needs no unsaved-changes prompt.
            if web_state::is_theme_pack_upload(&name, &bytes) {
                web_state::open_web_theme_pack_bytes(&mut self.editor, &bytes);
                continue;
            }
            let lower = name.to_ascii_lowercase();
            if lower.ends_with(".ccraft") {
                if let Some((name, bytes)) = self.web_unsaved.request_dropped_or_run(
                    web_state::WebPendingAction::OpenDroppedProject,
                    name,
                    bytes,
                    self.editor.session.revision,
                ) {
                    self.open_web_project_bytes(&name, &bytes);
                }
            } else if lower.ends_with(".pptx") {
                if let Some((name, bytes)) = self.web_unsaved.request_dropped_or_run(
                    web_state::WebPendingAction::ImportDroppedPptx,
                    name,
                    bytes,
                    self.editor.session.revision,
                ) {
                    let title = std::path::Path::new(&name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Imported course");
                    self.finish_import_pptx(&bytes, title);
                }
            } else if lower.ends_with(".zip") && coursecraft_scorm_import::looks_like_scorm(&bytes)
            {
                if let Some((name, bytes)) = self.web_unsaved.request_dropped_or_run(
                    web_state::WebPendingAction::ImportDroppedScorm,
                    name,
                    bytes,
                    self.editor.session.revision,
                ) {
                    let title = std::path::Path::new(&name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Imported course");
                    self.finish_import_scorm(&bytes, title);
                }
            } else if lower.ends_with(".ttf") || lower.ends_with(".otf") {
                self.editor.import_font(&name, &bytes);
            } else if lower.ends_with(".mp3")
                || lower.ends_with(".wav")
                || lower.ends_with(".ogg")
                || lower.ends_with(".m4a")
            {
                self.editor.import_audio(&name, &bytes);
            } else if coursecraft_ui_egui::is_video_file_name(&lower) {
                self.editor.import_video(&name, &bytes);
            } else if lower.ends_with(".lottie") || lower.ends_with(".json") {
                self.editor.import_lottie(&name, &bytes);
            } else {
                self.editor.import_image(&name, &bytes);
            }
        }
    }

    /// Open the browser file picker for a `.ccplayer.json` preset.
    fn pick_player_preset_web(&self, ctx: &egui::Context) {
        let tx = self.player_preset_tx.clone();
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let file = rfd::AsyncFileDialog::new()
                .add_filter(
                    coursecraft_ui_egui::tl!("CourseCraft Player"),
                    &["ccplayer.json", "json"],
                )
                .pick_file()
                .await;
            if let Some(file) = file {
                let name = file.file_name();
                let bytes = file.read().await;
                let _ = tx.send((name, bytes));
                ctx.request_repaint();
            }
        });
    }

    /// Validate and apply a `.ccplayer.json` preset chosen in the browser.
    fn apply_player_preset_bytes(&mut self, bytes: Vec<u8>) {
        if bytes.len() > coursecraft_course::MAX_PLAYER_PRESET_BYTES {
            self.editor
                .set_status(coursecraft_ui_egui::i18n::translate_with(
                    "Player preset exceeds {bytes} bytes",
                    &[(
                        "bytes",
                        &coursecraft_course::MAX_PLAYER_PRESET_BYTES.to_string(),
                    )],
                ));
            return;
        }
        match String::from_utf8(bytes) {
            Ok(text) => {
                if let Err(err) = self.editor.import_player_json(&text) {
                    self.editor.set_status(err);
                }
            }
            Err(e) => {
                self.editor
                    .set_status(coursecraft_ui_egui::i18n::translate_with(
                        "Player preset is not valid UTF-8: {error}",
                        &[("error", &e.to_string())],
                    ));
            }
        }
    }

    /// Download the media entry `src` from the browser.
    fn web_export_media(&mut self, src: &str) {
        let Some(bytes) = self.editor.media_get(src).map(std::sync::Arc::clone) else {
            self.editor
                .set_status(coursecraft_ui_egui::i18n::translate_with(
                    "“{src}” has no file to save",
                    &[("src", &coursecraft_ui_egui::i18n::ltr(src))],
                ));
            return;
        };
        let name = coursecraft_ui_egui::media_file_name(src);
        match wasm_app::web_download_bytes(&name, &bytes, "application/octet-stream") {
            Ok(()) => self
                .editor
                .set_status(coursecraft_ui_egui::i18n::translate_with(
                    "Downloaded {name}",
                    &[("name", &coursecraft_ui_egui::i18n::ltr(&name))],
                )),
            Err(e) => self
                .editor
                .set_status(coursecraft_ui_egui::i18n::translate_with(
                    "Couldn't download {name}: {error}",
                    &[
                        ("name", &coursecraft_ui_egui::i18n::ltr(&name)),
                        ("error", &e.to_string()),
                    ],
                )),
        }
    }
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn ensure_png_filename(suggested_name: &str) -> String {
    let trimmed = suggested_name.trim();
    if let Some((stem, ext)) = trimmed.rsplit_once('.')
        && ext.eq_ignore_ascii_case("png")
    {
        if stem.trim().is_empty() {
            "picture.png".to_owned()
        } else {
            trimmed.to_owned()
        }
    } else if trimmed.is_empty() {
        "picture.png".to_owned()
    } else {
        format!("{trimmed}.png")
    }
}

#[cfg(test)]
#[test]
fn m100_s13a_ensure_png_filename_handles_bare_png_and_empty() {
    assert_eq!(ensure_png_filename("Card"), "Card.png");
    assert_eq!(ensure_png_filename("Card.PNG"), "Card.PNG");
    assert_eq!(ensure_png_filename("png"), "png.png");
    assert_eq!(ensure_png_filename("PNG"), "PNG.png");
    assert_eq!(ensure_png_filename(".png"), "picture.png");
    assert_eq!(ensure_png_filename("  .PNG  "), "picture.png");
    assert_eq!(ensure_png_filename(""), "picture.png");
    assert_eq!(ensure_png_filename("   "), "picture.png");
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn m107_s11_same_frame_kokoro_completion_keeps_final_chunk_and_error_clears_queue() {
    use coursecraft_ai::AiReply;
    use coursecraft_ui_egui::audio_ai::AudioPhase;

    let mut app = EditorApp::new_desktop(initial_course(true), None);
    let ctx = egui::Context::default();
    let slide = app.editor.selection.slide.clone();
    let transcript_json =
        kokoro_speech::transcript_json_for_words(&[], 500).expect("valid transcript json");

    let poll_frame = |app: &mut EditorApp, time: f64| {
        let input = egui::RawInput {
            time: Some(time),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            // Exact order in EditorApp::show_app: poll_ai runs before poll_kokoro.
            app.poll_ai(ui.ctx());
            app.poll_kokoro(ui.ctx());
        });
        out.textures_delta.clear();
    };

    // 1. Single-chunk narration: chunk WAV and TimedSpeech completion arrive
    //    on the same frame; the chunk must be queued rather than dropped when
    //    phase transitions from Running to Ready.
    app.editor.open_speech_dialog();
    app.editor.ui.speech.phase = AudioPhase::Running;
    app.editor.ui.speech.course_epoch = app.editor.course_epoch();
    app.ai_course_epoch = Some(app.editor.course_epoch());
    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    let (preview_tx, preview_rx) = std::sync::mpsc::channel();
    preview_tx.send(b"RIFFchunk1".to_vec()).expect("send chunk");
    reply_tx
        .send(Ok(AiReply::TimedSpeech {
            audio: b"RIFFfull".to_vec(),
            transcript_json: transcript_json.clone(),
        }))
        .expect("send reply");
    drop(preview_tx);
    drop(reply_tx);
    app.ai.install_pending_local_speech_for_test(
        AiPurpose::Speech {
            slide: slide.clone(),
        },
        0.0,
        60.0,
        reply_rx,
        preview_rx,
    );
    poll_frame(&mut app, 1.0);
    assert_eq!(app.editor.ui.speech.phase, AudioPhase::Ready);
    assert_eq!(
        app.editor
            .ui
            .speech
            .preview_chunks
            .front()
            .map(Vec::as_slice),
        Some(b"RIFFchunk1".as_slice()),
        "1-chunk preview must be queued when completion arrives on the same frame"
    );
    assert!(!app.ai.has_kokoro_preview());

    // 2. Multi-chunk narration: chunk 1 is still playing when the final chunk
    //    and TimedSpeech completion arrive on the same frame; the final chunk
    //    must stay queued for advance_speech_preview.
    app.editor.ui.speech.phase = AudioPhase::Running;
    app.editor.ui.speech.playing = true;
    app.editor.ui.speech.preview_suppressed = false;
    app.editor.ui.speech.preview_chunks.clear();
    app.editor.ui.speech.course_epoch = app.editor.course_epoch();
    app.ai_course_epoch = Some(app.editor.course_epoch());
    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    let (preview_tx, preview_rx) = std::sync::mpsc::channel();
    preview_tx
        .send(b"RIFFfinal_chunk".to_vec())
        .expect("send final chunk");
    reply_tx
        .send(Ok(AiReply::TimedSpeech {
            audio: b"RIFFfull2".to_vec(),
            transcript_json,
        }))
        .expect("send reply");
    drop(preview_tx);
    drop(reply_tx);
    app.ai.install_pending_local_speech_for_test(
        AiPurpose::Speech {
            slide: slide.clone(),
        },
        1.0,
        60.0,
        reply_rx,
        preview_rx,
    );
    poll_frame(&mut app, 2.0);
    assert_eq!(app.editor.ui.speech.phase, AudioPhase::Ready);
    assert_eq!(
        app.editor
            .ui
            .speech
            .preview_chunks
            .front()
            .map(Vec::as_slice),
        Some(b"RIFFfinal_chunk".as_slice()),
        "final chunk must remain queued behind the currently playing chunk"
    );
    assert!(!app.ai.has_kokoro_preview());

    // 3. Error reply clears any queued preview chunks and the preview channel.
    app.editor.ui.speech.phase = AudioPhase::Running;
    app.editor.ui.speech.playing = false;
    app.editor.ui.speech.preview_suppressed = false;
    app.editor.ui.speech.preview_chunks.clear();
    app.editor.queue_speech_preview_chunk(b"RIFFstale".to_vec());
    app.editor.ui.speech.course_epoch = app.editor.course_epoch();
    app.ai_course_epoch = Some(app.editor.course_epoch());
    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    let (preview_tx, preview_rx) = std::sync::mpsc::channel();
    preview_tx
        .send(b"RIFFlate_before_err".to_vec())
        .expect("send chunk");
    reply_tx
        .send(Err("Synthesis failed.".to_string()))
        .expect("send error");
    drop(preview_tx);
    drop(reply_tx);
    app.ai.install_pending_local_speech_for_test(
        AiPurpose::Speech { slide },
        2.0,
        60.0,
        reply_rx,
        preview_rx,
    );
    poll_frame(&mut app, 3.0);
    assert_eq!(app.editor.ui.speech.phase, AudioPhase::Idle);
    assert!(
        app.editor.ui.speech.preview_chunks.is_empty(),
        "Err speech reply must clear queued preview chunks"
    );
    assert!(!app.ai.has_kokoro_preview());
}
