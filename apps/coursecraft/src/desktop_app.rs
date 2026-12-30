//! Desktop shell types, startup/CLI entry points, and desktop-only `EditorApp` methods.

use coursecraft_format::translation::{TranslationFormat, decode_translation_text};
use std::path::{Path, PathBuf};

use coursecraft_course::Course;
use coursecraft_ui_egui::{AiPurpose, Editor, EditorRequest, PackTarget};

use crate::autosave::Autosaver;
use crate::control_adapter::has_extension_ignore_ascii_case;
use crate::files::Project;
use crate::{
    EditorApp, agents, ai, autosave, crash, export, files, initial_course_and_media,
    into_arc_media, player_bundle, prefs, preview_server, publish, recent_previews,
    template_library, theme_library, updates, versions,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PendingAction {
    New,
    /// Close the course and return to the start page.
    Close,
    Open,
    /// Open a specific project file or folder (for example from drag-and-drop).
    OpenPath(PathBuf),
    /// Pick a project folder to open.
    OpenFolder,
    OpenRecent(usize),
    OpenExample(coursecraft_ui_egui::ExampleId),
    OpenTemplate(coursecraft_ui_egui::TemplateId),
    StartTutorial(String),
    Quit,
    CloseRequested,
    ImportPptx,
    /// Import a specific PowerPoint file (for example from drag-and-drop).
    ImportPptxPath(PathBuf),
    /// Pick a SCORM package (`.zip`) to import.
    ImportScorm,
    /// Import SCORM package bytes already read from this file (for example from drag-and-drop).
    ImportScormBytes(PathBuf, Vec<u8>),
    /// Open this kept version as a new, unsaved copy.
    OpenVersion(PathBuf),
}

#[derive(Debug, Clone)]
pub(crate) struct RestorePrompt {
    /// Project file the autosave belongs to, or `None` for an untitled project.
    pub(crate) file_path: Option<PathBuf>,
    pub(crate) autosave_path: PathBuf,
    pub(crate) time_str: String,
}

/// Shown when the project file changed on disk after it was opened or saved.
#[derive(Debug, Clone)]
pub(crate) struct ConflictPrompt {
    /// What the person was doing when Save was pressed, resumed after the choice.
    pub(crate) then: Option<PendingAction>,
    /// For a folder project, the files changed outside the app, by their path
    /// in the folder. Empty for a `.ccraft`.
    pub(crate) files: Vec<String>,
}

/// Result sent back from the background autosave thread.
pub(crate) struct AutosaveOutcome {
    pub(crate) revision: u64,
    pub(crate) epoch: u64,
    /// Stamp of the typed-but-uncommitted text the autosave included, if any.
    pub(crate) pending: Option<u64>,
    pub(crate) result: Result<bool, String>,
}

/// Whether a close request must be intercepted to ask about unsaved changes.
pub(crate) fn should_intercept_close(
    close_requested: bool,
    dirty: bool,
    allow_close: bool,
) -> bool {
    close_requested && dirty && !allow_close
}

/// Record `title` as the last sent title; returns true if it changed and must be sent.
pub(crate) fn title_changed(last: &mut Option<String>, title: &str) -> bool {
    if last.as_deref() == Some(title) {
        return false;
    }
    *last = Some(title.to_owned());
    true
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ScormZipRead {
    Ready(Vec<u8>),
    TooLarge(u64),
    NotScorm,
}

/// Read a `.zip` file when it is a SCORM package (a zip with `imsmanifest.xml` at its root) and
/// does not exceed `max_bytes`.
pub(crate) fn read_scorm_zip_with_cap(path: &Path, max_bytes: u64) -> ScormZipRead {
    if !has_extension_ignore_ascii_case(path, "zip") {
        return ScormZipRead::NotScorm;
    }
    let Ok(meta) = std::fs::metadata(path) else {
        return ScormZipRead::NotScorm;
    };
    if meta.len() > max_bytes {
        return ScormZipRead::TooLarge(meta.len());
    }
    match std::fs::read(path) {
        Ok(bytes) if coursecraft_scorm_import::looks_like_scorm(&bytes) => {
            ScormZipRead::Ready(bytes)
        }
        _ => ScormZipRead::NotScorm,
    }
}

/// The bytes of a `.zip` file when it is a SCORM package (a zip with `imsmanifest.xml` at its
/// root). An unreadable or other file gives `ScormZipRead::NotScorm`, so it takes the usual path
/// and error; a zip over the package size cap gives `ScormZipRead::TooLarge`.
fn read_scorm_zip(path: &Path) -> ScormZipRead {
    read_scorm_zip_with_cap(
        path,
        coursecraft_scorm_import::Limits::default().max_total_bytes,
    )
}

/// The course title an import falls back to: the file name without its extension.
fn import_title(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported course")
        .to_owned()
}

/// Restore prompt for `path` when a newer autosave exists next to it.
pub(crate) fn restore_prompt_for_path(path: &Path) -> Option<RestorePrompt> {
    let auto_path = autosave::autosave_path_for_project(Some(path), Path::new(""));
    if auto_path.exists() && autosave::is_autosave_newer(path, &auto_path) {
        Some(RestorePrompt {
            file_path: Some(path.to_path_buf()),
            time_str: autosave_time_str(&auto_path),
            autosave_path: auto_path,
        })
    } else {
        None
    }
}

/// Restore prompt for the newest untitled autosave in `config_dir` whose
/// owning process is no longer running, if any. Another window's live autosave
/// is never offered. `is_alive` tells whether a process id is running.
pub(crate) fn untitled_restore_prompt(
    config_dir: Option<&Path>,
    is_alive: &dyn Fn(u32) -> bool,
) -> Option<RestorePrompt> {
    let auto_path = autosave::orphaned_untitled_autosaves(config_dir?, is_alive)
        .into_iter()
        .next()?;
    Some(RestorePrompt {
        file_path: None,
        time_str: autosave_time_str(&auto_path),
        autosave_path: auto_path,
    })
}

pub(crate) fn autosave_time_str(auto_path: &Path) -> String {
    std::fs::metadata(auto_path)
        .and_then(|m| m.modified())
        .map(autosave::format_system_time)
        .unwrap_or_else(|_| "recent session".to_string())
}

/// Wakes the editor's UI thread when a control request arrives.
pub(crate) fn control_waker(
    slot: &std::sync::Arc<std::sync::Mutex<Option<egui::Context>>>,
) -> coursecraft_control::Waker {
    let slot = std::sync::Arc::clone(slot);
    std::sync::Arc::new(move || {
        if let Ok(guard) = slot.lock()
            && let Some(ctx) = guard.as_ref()
        {
            ctx.request_repaint();
        }
    })
}

impl EditorApp {
    pub(crate) fn new_desktop(course: Course, config_dir: Option<PathBuf>) -> Self {
        let kokoro = crate::kokoro_runtime::Runtime::new(config_dir.as_deref());
        let transcribe = crate::transcribe_runtime::TranscribeRuntime::new(config_dir.as_deref());
        let (prefs, prefs_notice) = config_dir.as_ref().map_or_else(
            || (prefs::Prefs::default(), None),
            |d| prefs::load_prefs_recovering(d),
        );

        let mut editor = Editor::new(course);
        // In the user's own config folder, so other accounts can't plant files.
        if let Some(dir) = config_dir.as_deref() {
            editor.set_clipboard_stash(Some(std::sync::Arc::new(
                crate::clipboard_stash::FolderStash::new(dir.join("clipboard-media")),
            )));
        }
        editor.set_recent(prefs.recent.clone());
        editor.set_recent_commands(prefs.recent_commands.clone());
        if let Some(dir) = config_dir.as_deref() {
            editor.set_library_templates_available(true);
            editor.set_library_templates(
                template_library::list_templates(dir)
                    .into_iter()
                    .map(|t| coursecraft_ui_egui::LibraryTemplateEntry {
                        id: t.id,
                        title: t.title,
                    })
                    .collect(),
            );
        }
        editor.set_theme_pack_support(config_dir.is_some());
        editor.set_publish_available(player_bundle::has_player());
        editor.player_size = Some(player_bundle::packed_size);
        // Packing takes a moment: have the size ready before Publish › Quality asks for it.
        if player_bundle::has_player() {
            std::thread::spawn(player_bundle::packed_size);
        }
        editor.set_automation_available(true);
        editor.set_updates_available(true);
        editor.set_auto_check_updates(prefs.auto_check_updates);
        editor.set_force_cpu_speech(prefs.speech_force_cpu);
        transcribe.set_force_cpu_speech(prefs.speech_force_cpu);
        editor.set_preview_choices_on_hover(prefs.preview_choices_on_hover);
        editor.set_flow_arrows(prefs.flow_arrows);
        editor.ui.prefs.show_off_slide_objects = prefs.show_off_slide_objects;
        editor.ui.timeline_scale = prefs.timeline_scale;
        editor.set_preview_device(prefs.preview_device);
        editor.set_preview_settings(prefs.preview_settings);
        editor.set_text_unit(prefs.text_unit);
        editor.set_renderer(prefs.renderer);
        editor.set_agent_exe_path(
            std::env::current_exe()
                .ok()
                .map(|path| path.display().to_string()),
        );
        editor.set_automation_enabled(prefs.automation_enabled);
        editor.set_theme_pref(prefs.theme.into());
        editor.set_language(&prefs.language);
        editor.set_layout_prefs(&prefs.layout());
        editor.set_coach_marks_done(prefs.coach_marks_done);
        editor.set_tutorials_done(prefs.tutorials_done.clone());
        editor.set_preferences(prefs.autosave_minutes_clamped(), prefs.default_slide.size());
        editor.set_author_name(&prefs.author_name);
        editor.set_versions_to_keep(prefs.versions_to_keep_clamped());
        editor.set_spell_preferences(prefs.spell_check_as_you_type, prefs.spell_words.clone());
        editor.enable_dictionary_files();
        editor.set_dictionary_folder(prefs.dictionary_folder.clone());
        editor.set_performance_mode(prefs.performance_mode.into());
        editor.set_ai_config(prefs.ai.as_ref().map(prefs::AiPrefs::to_config));
        editor.set_ai_source(
            prefs
                .ai
                .as_ref()
                .map_or(coursecraft_ai::AiSource::Endpoint, |ai| ai.source),
        );
        editor.set_elevenlabs_config(
            prefs
                .elevenlabs
                .as_ref()
                .map(prefs::ElevenLabsPrefs::to_config),
        );
        editor.set_speech_source(prefs.speech_source.into());
        editor.set_system_voice(&prefs.system_voice);
        editor.set_kokoro_settings(
            &prefs.kokoro_voice,
            if prefs.kokoro_speed_percent > 0 {
                prefs.kokoro_speed_percent as f32 / 100.0
            } else {
                1.0
            },
        );
        editor.set_screenshot_support(crate::screenshot::support());
        editor.set_transcription_available(true);
        editor.set_default_transcribe_model(&prefs.default_transcribe_model);
        editor.set_transcribe_models(transcribe.model_infos());
        editor.ui.show_welcome = true;
        editor.ui.has_loaded_course = false;

        let repaint_ctx = std::sync::Arc::new(std::sync::Mutex::new(None));
        let control_server = if prefs.automation_enabled {
            match coursecraft_control::ControlServer::start_with_waker(
                config_dir.as_deref(),
                Some(control_waker(&repaint_ctx)),
            ) {
                Ok(s) => {
                    editor.set_automation_port(Some(s.port()));
                    Some(s)
                }
                Err(e) => {
                    eprintln!("Warning: failed to start control server: {e}");
                    editor.set_automation_port(None);
                    None
                }
            }
        } else {
            None
        };

        let project = Project::new(editor.session.revision);
        let autosave_minutes = prefs.autosave_minutes_clamped();

        let (fonts_tx, fonts_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let index = std::sync::Arc::new(
                coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontIndex::scan_default(
                ),
            );
            let _ = fonts_tx.send(index);
        });

        Self {
            editor,
            ai: ai::AiClient::new(),
            ai_course_epoch: None,
            agents: agents::AgentClient::new(),
            recent_previews: recent_previews::RecentPreviews::default(),
            project,
            prefs,
            config_dir,
            autosaver: Autosaver {
                interval_minutes: Some(autosave_minutes),
                ..Autosaver::new()
            },
            autosave_rx: None,
            active_save: None,
            save_epoch: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
            pending_action: None,
            restore_prompt: None,
            error_modal: prefs_notice,
            conflict_prompt: None,
            open_latest_offer: None,
            allow_close: false,
            last_title: None,
            control_server,
            publish_worker: None,
            export_rx: None,
            pending_caption_replace: None,
            export_review_rx: None,
            scorm_import_job_rx: None,
            screenshot_rx: None,
            screenshot_probe_rx: None,
            system_fonts_rx: Some(fonts_rx),
            system_font_index: None,
            system_voices_rx: None,
            dictionary_rx: None,
            kokoro,
            transcribe,
            published_path: None,
            exported_path: None,
            preview_server: None,
            updates: updates::Runtime::default(),
            #[cfg(test)]
            test_export_path: None,
            #[cfg(test)]
            test_picked_audio: None,
            #[cfg(test)]
            test_picked_video: None,
            #[cfg(test)]
            test_picked_media_files: None,
            #[cfg(test)]
            test_picked_media_file: None,
            #[cfg(test)]
            test_export_media_path: None,
            theme_packs: theme_library::Jobs::default(),
            #[cfg(test)]
            test_save_as_path: None,
            #[cfg(test)]
            test_save_as_folder_path: None,
            #[cfg(test)]
            test_open_path: None,
            #[cfg(test)]
            test_open_folder_path: None,
            repaint_ctx,
        }
    }

    fn pick_audio_path(&mut self) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(path) = self.test_picked_audio.take() {
            return Some(path);
        }
        #[cfg(not(test))]
        {
            files::pick_audio_file()
        }
        #[cfg(test)]
        {
            None
        }
    }

    fn pick_video_path(&mut self) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(path) = self.test_picked_video.take() {
            return Some(path);
        }
        #[cfg(not(test))]
        {
            files::pick_video_file()
        }
        #[cfg(test)]
        {
            None
        }
    }

    fn pick_audio(&mut self, background: bool) {
        match self.pick_audio_path() {
            Some(path) => {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("audio.mp3")
                    .to_string();
                match std::fs::read(&path) {
                    Ok(bytes) => {
                        if background {
                            self.editor.import_background_audio(&name, &bytes);
                        } else {
                            self.editor.import_audio(&name, &bytes);
                        }
                    }
                    Err(e) => {
                        self.editor.pending_image_pick = None;
                        self.set_error(format!("Failed to read {name}: {e}"));
                    }
                }
            }
            None => {
                // Cancelled: any pending pick waiting for this file is off.
                self.editor.pending_image_pick = None;
            }
        }
    }

    /// Copy a picture file into the project and use it as the player logo or
    /// the course image.
    fn pick_player_image(&mut self, target: coursecraft_ui_egui::PlayerImage) {
        #[cfg(test)]
        let picked = self.test_picked_media_file.take();
        #[cfg(not(test))]
        let picked = rfd::FileDialog::new()
            .add_filter(
                coursecraft_ui_egui::tl!("Images (*.png, *.jpg, *.jpeg, *.webp, *.gif, *.svg)"),
                &["png", "jpg", "jpeg", "webp", "gif", "svg"],
            )
            .pick_file();
        let Some(path) = picked else {
            return;
        };
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("picture.png")
            .to_string();
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.set_error(format!("Failed to read {name}: {e}"));
                return;
            }
        };
        if !coursecraft_course::is_image_src(&name) {
            self.editor
                .set_status(coursecraft_ui_egui::i18n::translate_with(
                    "{name} is not a picture CourseCraft can show.",
                    &[("name", &coursecraft_ui_egui::i18n::ltr(&name))],
                ));
            return;
        }
        let src = match target {
            coursecraft_ui_egui::PlayerImage::Logo | coursecraft_ui_egui::PlayerImage::Backdrop => {
                self.editor.add_player_media(&name, &bytes)
            }
            coursecraft_ui_egui::PlayerImage::Cover => self.editor.add_media_bytes(&name, &bytes),
        };
        if let Some(src) = src {
            self.editor.set_player_image(target, Some(&src));
        }
    }

    /// Copy any file into the project and point resource `resource` at it.
    fn pick_resource_file(&mut self, resource: &str) {
        #[cfg(test)]
        let picked = self.test_picked_media_file.take();
        #[cfg(not(test))]
        let picked = rfd::FileDialog::new().pick_file();
        let Some(path) = picked else {
            return;
        };
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("document")
            .to_string();
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.set_error(format!("Failed to read {name}: {e}"));
                return;
            }
        };
        if let Some(src) = self.editor.add_player_media(&name, &bytes) {
            self.editor.set_resource_file(resource, &src);
        }
    }

    fn pick_media_files(&mut self) -> Vec<PathBuf> {
        #[cfg(test)]
        if let Some(paths) = self.test_picked_media_files.take() {
            return paths;
        }
        rfd::FileDialog::new()
            .add_filter(
                coursecraft_ui_egui::tl!("Media (*.png, *.jpg, *.jpeg, *.webp, *.gif, *.svg, *.emf, *.wmf, *.mp3, *.wav, *.ogg, *.m4a, *.mp4, *.webm, *.mov, *.m4v, *.json, *.lottie, *.vtt, *.srt, *.ttf, *.otf)"),
                &[
                    "png", "jpg", "jpeg", "webp", "gif", "svg", "emf", "wmf", "mp3", "wav", "ogg",
                    "m4a", "mp4", "webm", "mov", "m4v", "json", "lottie", "vtt", "srt", "ttf", "otf",
                ],
            )
            .pick_files()
            .unwrap_or_default()
    }

    fn pick_media_file(&mut self) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(path) = self.test_picked_media_file.take() {
            return Some(path);
        }
        rfd::FileDialog::new()
            .add_filter(
                coursecraft_ui_egui::tl!("Media (*.png, *.jpg, *.jpeg, *.webp, *.gif, *.svg, *.emf, *.wmf, *.mp3, *.wav, *.ogg, *.m4a, *.mp4, *.webm, *.mov, *.m4v, *.json, *.lottie, *.vtt, *.srt, *.ttf, *.otf)"),
                &[
                    "png", "jpg", "jpeg", "webp", "gif", "svg", "emf", "wmf", "mp3", "wav", "ogg",
                    "m4a", "mp4", "webm", "mov", "m4v", "json", "lottie", "vtt", "srt", "ttf", "otf",
                ],
            )
            .pick_file()
    }

    fn import_media_files(&mut self) {
        let mut added = 0usize;
        let mut failed = 0usize;
        let mut failures = Vec::new();
        let mut shrunk_notes = Vec::new();
        for path in self.pick_media_files() {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("media")
                .to_string();
            match std::fs::read(&path) {
                Ok(bytes) => {
                    if self.editor.import_to_library(&name, &bytes).is_some() {
                        added = added.saturating_add(1);
                        if let Some(note) = self.editor.take_shrunk_note() {
                            shrunk_notes.push(note);
                        }
                    }
                }
                Err(error) => {
                    failed += 1;
                    if failures.len() < 3 {
                        failures.push(format!(
                            "{} ({error})",
                            coursecraft_ui_egui::i18n::ltr(&name)
                        ));
                    }
                }
            }
        }
        let mut parts = Vec::new();
        if added > 0 {
            parts.push(coursecraft_ui_egui::i18n::I18N.trn(
                coursecraft_ui_egui::i18n::current(),
                added as u64,
                "Imported {n} file.",
                "Imported {n} files.",
            ));
        }
        if failed > 0 {
            let list = coursecraft_ui_egui::i18n::join_list(&failures);
            let msg = if failed > failures.len() {
                coursecraft_ui_egui::i18n::translate_with(
                    "Couldn't read {failed}: {list} and {more} more.",
                    &[
                        ("failed", &failed.to_string()),
                        ("list", &list),
                        ("more", &(failed - failures.len()).to_string()),
                    ],
                )
            } else {
                coursecraft_ui_egui::i18n::translate_with(
                    "Couldn't read {failed}: {list}.",
                    &[("failed", &failed.to_string()), ("list", &list)],
                )
            };
            parts.push(msg);
        }
        if !shrunk_notes.is_empty() {
            parts.extend(shrunk_notes);
        }
        if added > 0 {
            parts.push(coursecraft_ui_egui::tl!("File operations are not undoable.").to_owned());
        }
        if !parts.is_empty() {
            self.editor
                .set_status(parts.join(coursecraft_ui_egui::tc!("sentence separator", " ")));
        }
    }

    fn replace_media_file(&mut self, src: &str) {
        let Some(path) = self.pick_media_file() else {
            return;
        };
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("media")
            .to_string();
        match std::fs::read(&path) {
            Ok(bytes) => {
                if self.editor.replace_media_bytes(src, &bytes) {
                    let fit_note = self.editor.take_media_fit_note();
                    let shrunk_note = self.editor.take_shrunk_note();
                    let note = match (shrunk_note, fit_note) {
                        (Some(shrunk), Some(fit)) => Some(format!("{shrunk} {fit}")),
                        (Some(shrunk), None) => Some(shrunk),
                        (None, fit) => fit,
                    };
                    if let Some(note) = note {
                        self.editor.set_status(coursecraft_ui_egui::i18n::translate_with(
                            "Replaced {src} with {name}. {note} File operations are not undoable.",
                            &[
                                ("src", &coursecraft_ui_egui::i18n::ltr(src)),
                                ("name", &coursecraft_ui_egui::i18n::ltr(&name)),
                                ("note", &note),
                            ],
                        ));
                    } else {
                        self.editor
                            .set_status(coursecraft_ui_egui::i18n::translate_with(
                                "Replaced {src} with {name}. File operations are not undoable.",
                                &[
                                    ("src", &coursecraft_ui_egui::i18n::ltr(src)),
                                    ("name", &coursecraft_ui_egui::i18n::ltr(&name)),
                                ],
                            ));
                    }
                }
            }
            Err(error) => self
                .editor
                .set_status(coursecraft_ui_egui::i18n::translate_with(
                    "Couldn't read {name} to replace {src}: {error}",
                    &[
                        ("name", &coursecraft_ui_egui::i18n::ltr(&name)),
                        ("src", &coursecraft_ui_egui::i18n::ltr(src)),
                        ("error", &error.to_string()),
                    ],
                )),
        }
    }

    /// Save the media entry `src` to a file the author picks.
    fn export_media_file(&mut self, src: &str) {
        let Some(bytes) = self.editor.media_get(src).map(std::sync::Arc::clone) else {
            self.editor
                .set_status(coursecraft_ui_egui::i18n::translate_with(
                    "“{src}” has no file to save",
                    &[("src", &coursecraft_ui_egui::i18n::ltr(src))],
                ));
            return;
        };
        let name = coursecraft_ui_egui::media_file_name(src);
        #[cfg(test)]
        let picked = self.test_export_media_path.take();
        #[cfg(not(test))]
        let picked = files::pick_media_save_file(&name);
        let Some(path) = picked else {
            return;
        };
        if let Some(message) = self.course_output_conflict(&path) {
            self.error_modal = Some(message);
            return;
        }
        match files::write_atomic(&path, &bytes) {
            Ok(()) => self
                .editor
                .set_status(coursecraft_ui_egui::i18n::translate_with(
                    "Saved {path}",
                    &[(
                        "path",
                        &coursecraft_ui_egui::i18n::ltr(&path.display().to_string()),
                    )],
                )),
            Err(e) => {
                self.error_modal = Some(coursecraft_ui_egui::i18n::translate_with(
                    "Failed to save {name}: {error}",
                    &[
                        ("name", &coursecraft_ui_egui::i18n::ltr(&name)),
                        ("error", &e.to_string()),
                    ],
                ));
            }
        }
    }

    /// Startup flow: open the file given on the command line (through the normal
    /// open path), or offer to recover a leftover untitled autosave, or stay on welcome screen.
    pub(crate) fn startup(&mut self, initial_path: Option<PathBuf>, blank: bool) {
        self.scan_theme_packs();
        if let Some(note) = self.config_dir.as_deref().and_then(crash::read_crash_note) {
            self.editor.set_crash_note(Some(note));
        }
        if !cfg!(test) && !updates::suppressed_by_env() {
            self.updates.set_enabled(self.prefs.auto_check_updates);
        }
        if blank {
            self.editor.ui.show_welcome = false;
            self.editor.ui.has_loaded_course = true;
            return;
        }
        // A theme pack given at launch is shown over the start page.
        let (pack, initial_path) = match initial_path {
            Some(path) if theme_library::is_pack_file(&path) => (Some(path), None),
            other => (None, other),
        };
        if let Some(path) = pack {
            self.initiate_open(path);
        }
        match initial_path {
            Some(path) => {
                self.initiate_open(path);
                self.editor.ui.show_welcome = false;
                self.editor.ui.has_loaded_course = true;
            }
            None => {
                self.restore_prompt = untitled_restore_prompt(
                    self.config_dir.as_deref(),
                    &autosave::process_is_alive,
                );
                if self.restore_prompt.is_some() {
                    self.editor.ui.show_welcome = false;
                }
            }
        }
    }

    /// Show an error once, in red in the status bar and in the error history.
    /// It is not also set as a neutral status message.
    pub(crate) fn set_error(&mut self, message: String) {
        self.editor.ui.report.record(&message);
        self.editor.ui.error_history.push(message.clone());
        self.editor.ui.last_error = Some((message, self.editor.ui.current_time));
    }

    /// The rows for the Version History window.
    fn version_rows(&self) -> Vec<coursecraft_ui_egui::version_history::VersionRow> {
        let (Some(dir), Some(path)) = (self.config_dir.as_deref(), self.project.path.as_deref())
        else {
            return Vec::new();
        };
        versions::list_versions(dir, path)
            .into_iter()
            .map(|v| coursecraft_ui_egui::version_history::VersionRow {
                when: v.when(),
                size: versions::format_size(v.size),
                slides: v.slides,
                id: v.id,
            })
            .collect()
    }

    /// Open a kept version as a new, unsaved copy named "<title> (restored <date>)".
    /// The original project file is never touched; saving asks for a new name.
    pub(crate) fn open_version_copy(&mut self, version: &Path) {
        match files::open_from(version) {
            Ok((mut course, media)) => {
                let stem = version
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default();
                course.title =
                    format!("{} (restored {})", course.title, versions::local_when(stem));
                let media_arc = into_arc_media(media);
                self.editor.replace_course(course);
                self.editor.set_project_media(media_arc);
                self.project = Project::new(self.editor.session.revision);
                // Unsaved until the person saves it under a name.
                self.project.saved_revision = u64::MAX;
                self.reset_autosaver();
            }
            Err(err) => self.error_modal = Some(err),
        }
    }

    pub(crate) fn bump_save_epoch(&self) {
        self.save_epoch
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    }

    pub(crate) fn reset_autosaver(&mut self) {
        self.bump_save_epoch();
        self.autosaver = Autosaver::new();
        self.autosaver.interval_minutes = Some(self.prefs.autosave_minutes_clamped());
    }

    pub(crate) fn pick_save_file_path(&mut self, title: &str) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(path) = self.test_save_as_path.take() {
            return Some(path);
        }
        files::pick_save_file(title)
    }

    pub(crate) fn pick_save_folder_path(&mut self, title: &str) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(path) = self.test_save_as_folder_path.take() {
            return Some(path);
        }
        files::pick_save_folder(title)
    }

    fn pick_open_file_path(&mut self) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(path) = self.test_open_path.take() {
            return Some(path);
        }
        files::pick_open_file()
    }

    fn pick_open_folder_path(&mut self) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(path) = self.test_open_folder_path.take() {
            return Some(path);
        }
        files::pick_project_folder()
    }

    /// Open version `id` as a copy, after the unsaved-changes prompt if needed.
    fn request_open_version(&mut self, id: &str, ctx: &egui::Context) {
        let path = self
            .config_dir
            .as_deref()
            .zip(self.project.path.as_deref())
            .and_then(|(dir, project)| versions::version_path(dir, project, id));
        let Some(path) = path else {
            self.editor
                .set_status(coursecraft_ui_egui::tl!("That version no longer exists."));
            return;
        };
        self.editor.flush_pending_edits();
        if self.has_unsaved_work() {
            self.pending_action = Some(PendingAction::OpenVersion(path));
        } else {
            self.execute_pending_action(PendingAction::OpenVersion(path), ctx);
        }
    }

    /// Delete version `id` and refresh the Version History rows.
    fn request_delete_version(&mut self, id: &str) {
        let result = self
            .config_dir
            .as_deref()
            .zip(self.project.path.as_deref())
            .map_or(Ok(()), |(dir, project)| {
                versions::delete_version(dir, project, id)
            });
        if let Err(e) = result {
            self.editor.set_status(e);
        }
        let rows = self.version_rows();
        self.editor.set_version_rows(rows);
    }

    /// Open the autosave of `prompt`. The autosave of another, ended untitled
    /// session then moves to this session's own file, so it is offered once only.
    pub(crate) fn restore_autosave(&mut self, prompt: &RestorePrompt) {
        let had_error = self.error_modal.is_some();
        self.finish_open(&prompt.autosave_path, prompt.file_path.clone(), true);
        if prompt.file_path.is_none()
            && !had_error
            && self.error_modal.is_none()
            && let Some(dir) = self.config_dir.as_deref()
        {
            let own = autosave::autosave_path_for_project(None, dir);
            if own != prompt.autosave_path && std::fs::rename(&prompt.autosave_path, &own).is_ok() {
                autosave::write_owner_marker(&own);
                autosave::delete_untitled_autosave(&prompt.autosave_path);
            }
        }
    }

    pub(crate) fn finish_open(
        &mut self,
        path_to_read: &Path,
        final_path: Option<PathBuf>,
        is_restored: bool,
    ) {
        let opened = if path_to_read.is_dir() {
            files::open_folder_from(path_to_read).map(|(loaded, record)| (loaded, Some(record)))
        } else {
            files::open_from(path_to_read).map(|loaded| (loaded, None))
        };
        match opened {
            Ok(((course, media), record)) => {
                let media_arc = into_arc_media(media);
                self.editor.replace_course(course);
                self.editor.set_project_media(media_arc);
                self.project.path = final_path.clone();
                // A restored autosave of a folder project has no record of the
                // folder yet, so its first save writes every file.
                self.project.folder = match (record, final_path.as_deref()) {
                    (Some(record), _) => Some(record),
                    (None, Some(path)) if path.is_dir() => {
                        Some(coursecraft_format::FolderRecord::new())
                    }
                    _ => None,
                };
                self.project.record_disk_stamp();
                if is_restored {
                    self.project.saved_revision = u64::MAX;
                } else {
                    self.project.saved_revision = self.editor.session.revision;
                }
                self.editor.set_status(if is_restored {
                    coursecraft_ui_egui::tl!("Restored from autosave")
                } else {
                    coursecraft_ui_egui::tl!("Opened")
                });
                if let Some(ref path) = final_path {
                    self.prefs.add_recent(path);
                    if let Some(ref dir) = self.config_dir {
                        let _ = prefs::save_prefs(dir, &self.prefs);
                    }
                    self.editor.set_recent(self.prefs.recent.clone());
                }
                self.reset_autosaver();
            }
            Err(err) => {
                // A damaged project: offer its newest readable version if any.
                self.open_latest_offer = final_path.as_deref().and_then(|p| {
                    let dir = self.config_dir.as_deref()?;
                    versions::latest_readable(dir, p).map(|v| v.path)
                });
                self.error_modal = Some(err);
            }
        }
    }

    pub(crate) fn initiate_open(&mut self, path: PathBuf) {
        // A theme pack holds a look and no course: show it, leave the project alone.
        if theme_library::is_pack_file(&path) {
            self.open_theme_pack_file(path, true);
            return;
        }
        if has_extension_ignore_ascii_case(&path, "story") {
            if coursecraft_story::IMPORT_ENABLED {
                self.import_story_file(&path);
            } else {
                self.editor
                    .set_document_error(coursecraft_story::IMPORT_UNAVAILABLE.to_owned());
            }
            return;
        }
        match read_scorm_zip(&path) {
            ScormZipRead::Ready(bytes) => {
                self.start_import_scorm_bytes(bytes, import_title(&path));
                return;
            }
            ScormZipRead::TooLarge(_) => {
                self.report_scorm_too_large();
                return;
            }
            ScormZipRead::NotScorm => {}
        }
        if let Some(prompt) = restore_prompt_for_path(&path) {
            self.restore_prompt = Some(prompt);
        } else {
            self.finish_open(&path, Some(path.clone()), false);
        }
    }

    fn perform_open_recent(&mut self, idx: usize) {
        let Some(path_str) = self.prefs.recent.get(idx).cloned() else {
            return;
        };
        let path = PathBuf::from(&path_str);
        if !path.exists() {
            self.prefs.remove_recent(&path);
            if let Some(ref dir) = self.config_dir {
                let _ = prefs::save_prefs(dir, &self.prefs);
            }
            self.editor.set_recent(self.prefs.recent.clone());
            self.error_modal = Some(coursecraft_ui_egui::i18n::translate_with(
                "File not found: {path}",
                &[(
                    "path",
                    &coursecraft_ui_egui::i18n::ltr(&path.display().to_string()),
                )],
            ));
            return;
        }
        self.initiate_open(path);
    }

    pub(crate) fn execute_pending_action(&mut self, action: PendingAction, ctx: &egui::Context) {
        match action {
            PendingAction::New => {
                let course = self.prefs.blank_course();
                self.editor.replace_course(course);
                self.project = Project::new(self.editor.session.revision);
                self.reset_autosaver();
            }
            PendingAction::Close => {
                let course = self.prefs.blank_course();
                self.editor.close_project(course);
                self.project = Project::new(self.editor.session.revision);
                self.reset_autosaver();
            }
            PendingAction::Open => {
                if let Some(path) = self.pick_open_file_path() {
                    self.initiate_open(path);
                }
            }
            PendingAction::OpenPath(path) => {
                self.initiate_open(path);
            }
            PendingAction::OpenFolder => {
                if let Some(path) = self.pick_open_folder_path() {
                    self.initiate_open(path);
                }
            }
            PendingAction::OpenRecent(idx) => {
                self.perform_open_recent(idx);
            }
            PendingAction::OpenExample(id) => {
                self.editor.open_example(id);
                self.project = Project::new(self.editor.session.revision);
                self.reset_autosaver();
            }
            PendingAction::OpenTemplate(id) => {
                self.editor.open_template(id);
                self.project = Project::new(self.editor.session.revision);
                self.reset_autosaver();
            }
            PendingAction::StartTutorial(id) => {
                if self.editor.start_tutorial(&id) {
                    self.project = Project::new(self.editor.session.revision);
                    self.reset_autosaver();
                }
            }
            PendingAction::Quit | PendingAction::CloseRequested => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            PendingAction::OpenVersion(path) => {
                self.open_version_copy(&path);
            }
            PendingAction::ImportPptx => {
                if let Some(path) = files::pick_pptx_file() {
                    self.import_pptx_file(&path);
                }
            }
            PendingAction::ImportPptxPath(path) => {
                self.import_pptx_file(&path);
            }
            PendingAction::ImportScorm => {
                if let Some(path) = files::pick_scorm_file() {
                    self.import_scorm_file(&path);
                }
            }
            PendingAction::ImportScormBytes(path, bytes) => {
                self.start_import_scorm_bytes(bytes, import_title(&path));
            }
        }
    }

    pub(crate) fn update_autosave(&mut self, ctx: &egui::Context) {
        if let Some(rx) = self.autosave_rx.take() {
            match rx.try_recv() {
                Ok(outcome) => {
                    let current_epoch = self.save_epoch.load(std::sync::atomic::Ordering::Acquire);
                    if matches!(outcome.result, Ok(true)) && outcome.epoch == current_epoch {
                        // A save that held typing not yet in the course does not stand
                        // for its revision: the typing may still be abandoned.
                        self.autosaver.last_autosaved_pending = outcome.pending;
                        if outcome.pending.is_none() {
                            self.autosaver.last_autosaved_revision = Some(outcome.revision);
                        } else {
                            // The file now holds typing the course does not. If that is
                            // abandoned the revision is unchanged, so forget which revision
                            // was last written: the clean one must be written again.
                            self.autosaver.last_autosaved_revision = None;
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.autosave_rx = Some(rx);
                }
            }
        }

        let current_time = ctx.input(|i| i.time);
        // Text the author is still typing is not in the course until the edit ends or the
        // field is left, but it must reach the autosave and count as an unsaved change.
        let pending = self.editor.pending_draft_stamp();
        let is_dirty = self.project.is_dirty(&self.editor.session);
        let rev = self.editor.session.revision;
        // The autosave holds typing that was then given up, and the project file has
        // everything else: a clean course has nothing to restore.
        if self.autosave_rx.is_none()
            && !is_dirty
            && pending.is_none()
            && self.autosaver.last_autosaved_pending.is_some()
            && let Some(auto_path) = autosave::autosave_target_path(
                self.project.path.as_deref(),
                self.config_dir.as_deref(),
            )
        {
            // Takes the owner marker of an untitled course with it.
            autosave::delete_untitled_autosave(&auto_path);
            self.autosaver.last_autosaved_pending = None;
        }
        if self.autosave_rx.is_none()
            && self
                .autosaver
                .take_due_pending(current_time, is_dirty, rev, pending)
            && let Some(auto_path) = autosave::autosave_target_path(
                self.project.path.as_deref(),
                self.config_dir.as_deref(),
            )
        {
            if self.project.path.is_none() {
                autosave::write_owner_marker(&auto_path);
            }
            let course = self.editor.course_for_autosave();
            let media = self.editor.used_media();
            let epoch = self.save_epoch.load(std::sync::atomic::Ordering::Acquire);
            let epoch_ref = std::sync::Arc::clone(&self.save_epoch);
            let ctx_wake = ctx.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            if std::thread::Builder::new()
                .name("coursecraft-autosave".into())
                .spawn(move || {
                    let result = autosave::write_autosave_arc_guarded(
                        &course, &media, &auto_path, &epoch_ref, epoch,
                    );
                    let _ = tx.send(AutosaveOutcome {
                        revision: rev,
                        epoch,
                        pending,
                        result,
                    });
                    ctx_wake.request_repaint();
                })
                .is_ok()
            {
                self.autosave_rx = Some(rx);
            }
        }
        if (is_dirty || pending.is_some())
            && let Some(wait) = self.autosaver.secs_until_next(current_time)
        {
            // Autosave is a timer, so never wake the UI more often than once
            // a second just to check it. The extra half second is the usual
            // margin; the floor keeps a nearly-due timer from busy-polling.
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((wait + 0.5).max(1.0)));
        }
    }

    fn pick_lottie(&mut self) {
        if let Some(path) = files::pick_lottie_file() {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("animation.json")
                .to_string();
            match std::fs::read(&path) {
                Ok(bytes) => {
                    self.editor.import_lottie(&name, &bytes);
                }
                Err(e) => self.set_error(format!("Failed to read {name}: {e}")),
            }
        }
    }

    fn pick_web_folder(&mut self) {
        #[cfg(test)]
        let picked = self.test_picked_media_file.take();
        #[cfg(not(test))]
        let picked = files::pick_web_folder();
        let Some(path) = picked else {
            return;
        };
        let existing: Vec<String> = self
            .editor
            .media
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        match files::import_web_folder_or_choose(&path, &existing) {
            Ok(files::WebFolderOutcome::Ready(import)) => {
                if coursecraft_ui_egui::insert_web_object(
                    &mut self.editor,
                    coursecraft_course::WebSource::Folder {
                        path: import.path,
                        entry: import.entry,
                    },
                )
                .is_some()
                {
                    for (name, bytes) in import.files {
                        self.editor.add_raw_media(name, bytes.into());
                    }
                }
            }
            Ok(files::WebFolderOutcome::ChooseEntry {
                path,
                entries,
                files,
            }) => {
                self.editor
                    .open_web_entry_picker(coursecraft_ui_egui::PendingWebFolder {
                        path,
                        entries,
                        files,
                    });
            }
            Err(error) => self.editor.set_status(error),
        }
    }

    fn pick_web_file(&mut self) {
        #[cfg(test)]
        let picked = self.test_picked_media_file.take();
        #[cfg(not(test))]
        let picked = files::pick_web_file();
        let Some(path) = picked else {
            return;
        };
        let existing: Vec<String> = self
            .editor
            .media
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        match files::import_web_file(&path, &existing) {
            Ok(import) => {
                if coursecraft_ui_egui::insert_web_object(
                    &mut self.editor,
                    coursecraft_course::WebSource::Folder {
                        path: import.path,
                        entry: import.entry,
                    },
                )
                .is_some()
                {
                    for (name, bytes) in import.files {
                        self.editor.add_raw_media(name, bytes.into());
                    }
                }
            }
            Err(error) => self.editor.set_status(error),
        }
    }

    fn pick_web_pdf(&mut self) {
        #[cfg(test)]
        let picked = self.test_picked_media_file.take();
        #[cfg(not(test))]
        let picked = files::pick_web_pdf_file();
        let Some(path) = picked else {
            return;
        };
        let existing: Vec<String> = self
            .editor
            .media
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        match files::import_web_pdf(&path, &existing) {
            Ok(import) => {
                if coursecraft_ui_egui::insert_web_object(
                    &mut self.editor,
                    coursecraft_course::WebSource::Folder {
                        path: import.path,
                        entry: import.entry,
                    },
                )
                .is_some()
                {
                    for (name, bytes) in import.files {
                        self.editor.add_raw_media(name, bytes.into());
                    }
                }
            }
            Err(error) => self.editor.set_status(error),
        }
    }

    /// True when the open course has unsaved changes or an open dialog holds
    /// uncommitted edits/drafts.
    pub(crate) fn has_unsaved_work(&self) -> bool {
        self.project.is_dirty(&self.editor.session) || self.editor.has_unsaved_dialog_edits()
    }

    /// Run `action` now, or ask about unsaved changes first.
    pub(crate) fn guard_unsaved(&mut self, action: PendingAction, ctx: &egui::Context) {
        self.editor.flush_pending_edits();
        if self.has_unsaved_work() {
            self.pending_action = Some(action);
        } else {
            self.execute_pending_action(action, ctx);
        }
    }

    /// Write the preferences file, when there is a config folder.
    fn persist_prefs(&self) {
        if let Some(ref dir) = self.config_dir {
            let _ = prefs::save_prefs(dir, &self.prefs);
        }
    }

    fn is_blocked_file_request(&self, req: &EditorRequest) -> bool {
        let modal_open = self.pending_action.is_some()
            || self.conflict_prompt.is_some()
            || self.restore_prompt.is_some()
            || self.pending_caption_replace.is_some()
            || self.error_modal.is_some();
        modal_open
            && matches!(
                req,
                EditorRequest::New
                    | EditorRequest::Close
                    | EditorRequest::Open
                    | EditorRequest::Save
                    | EditorRequest::SaveAs
                    | EditorRequest::StartTutorial(_)
                    | EditorRequest::Quit
            )
    }

    /// Starts an update check, or says one is already running.
    fn check_for_updates(&mut self) {
        if self.updates.request_check() == updates::CheckRequest::AlreadyChecking {
            self.editor
                .set_status(coursecraft_ui_egui::tl!("Checking for updates…"));
        }
    }

    /// Run an import that replaces the course now, or after the unsaved-changes prompt.
    fn start_import(&mut self, action: PendingAction, ctx: &egui::Context) {
        self.editor.flush_pending_edits();
        if self.has_unsaved_work() {
            self.pending_action = Some(action);
        } else {
            self.execute_pending_action(action, ctx);
        }
    }

    fn pick_state_pictures(&mut self, slide: &str, object: &str) {
        let Some(paths) = files::pick_image_files() else {
            return;
        };
        self.load_state_pictures(slide, object, paths, |path| std::fs::read(path));
    }

    fn load_state_pictures(
        &mut self,
        slide: &str,
        object: &str,
        paths: Vec<PathBuf>,
        mut read: impl FnMut(&Path) -> std::io::Result<Vec<u8>>,
    ) {
        if paths.is_empty() {
            return;
        }
        let Some(existing_states) = self
            .editor
            .session
            .course
            .slide(slide)
            .and_then(|s| s.object(object))
            .filter(|(o, _)| matches!(o.kind, coursecraft_course::ObjectKind::Image { .. }))
            .map(|(o, _)| o.states.len())
        else {
            self.editor.add_states_from_pictures(slide, object, &[]);
            return;
        };

        let max_states = coursecraft_course::MAX_STATES_PER_OBJECT;
        let remaining = max_states.saturating_sub(existing_states);
        let skipped = paths.len().saturating_sub(remaining);
        if remaining == 0 {
            self.editor
                .set_status(state_pictures_at_cap_status(skipped, max_states));
            return;
        }

        let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(paths.len().min(remaining));
        let mut last_read_error: Option<(String, String)> = None;
        for path in paths.into_iter().take(remaining) {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("image.png")
                .to_string();
            match read(&path) {
                Ok(bytes) => loaded.push((name, bytes)),
                Err(error) => last_read_error = Some((name, error.to_string())),
            }
        }

        let added = if loaded.is_empty() {
            0
        } else {
            self.editor.add_states_from_pictures(slide, object, &loaded)
        };
        let err_ref = last_read_error
            .as_ref()
            .map(|(name, error)| (name.as_str(), error.as_str()));
        if let Some(msg) = state_pictures_status(added, skipped, err_ref, max_states) {
            self.editor.set_status(msg);
        }
    }

    /// Open a recent file; a theme pack leaves the open course as it is, so nothing is asked.
    fn request_open_recent(&mut self, idx: usize, ctx: &egui::Context) {
        let pack = self
            .prefs
            .recent
            .get(idx)
            .is_some_and(|p| theme_library::is_pack_file(Path::new(p)));
        if pack {
            self.perform_open_recent(idx);
        } else {
            self.guard_unsaved(PendingAction::OpenRecent(idx), ctx);
        }
    }

    pub(crate) fn handle_request(&mut self, req: EditorRequest, ctx: &egui::Context) {
        // A manual save has the whole window; nothing else runs until it ends.
        if self.is_saving() || self.is_blocked_file_request(&req) {
            return;
        }
        let Some(req) = self.handle_theme_request(req, ctx) else {
            return;
        };
        match req {
            // Handled by `handle_theme_request` above.
            EditorRequest::PickThemePack
            | EditorRequest::LoadThemePack { .. }
            | EditorRequest::SaveThemePack { .. }
            | EditorRequest::ExportThemePack { .. }
            | EditorRequest::RenameThemePack { .. }
            | EditorRequest::DeleteThemePack { .. }
            | EditorRequest::ShowThemePack { .. }
            | EditorRequest::RefreshThemePacks
            | EditorRequest::NewCourseWithThemePack => {}
            EditorRequest::New => self.guard_unsaved(PendingAction::New, ctx),
            EditorRequest::Close => self.guard_unsaved(PendingAction::Close, ctx),
            EditorRequest::Open => self.guard_unsaved(PendingAction::Open, ctx),
            EditorRequest::OpenFolder => self.guard_unsaved(PendingAction::OpenFolder, ctx),
            EditorRequest::SaveAsFolder => {
                self.begin_save_as_folder(None);
            }
            EditorRequest::OpenRecent(idx) => self.request_open_recent(idx, ctx),
            EditorRequest::OpenExample(id) => {
                self.guard_unsaved(PendingAction::OpenExample(id), ctx);
            }
            EditorRequest::OpenTemplate(id) => {
                self.guard_unsaved(PendingAction::OpenTemplate(id), ctx);
            }
            EditorRequest::StartTutorial(id) => {
                self.guard_unsaved(PendingAction::StartTutorial(id), ctx);
            }
            EditorRequest::Save => {
                self.begin_save(None);
            }
            EditorRequest::ShowVersionHistory => {
                let rows = self.version_rows();
                self.editor.show_version_history(rows);
            }
            EditorRequest::DiscardCrashNote => {
                if let Some(dir) = self.config_dir.as_deref() {
                    crash::delete_crash_note(dir);
                }
            }
            EditorRequest::OpenVersionCopy { id } => self.request_open_version(&id, ctx),
            EditorRequest::DeleteVersion { id } => self.request_delete_version(&id),
            EditorRequest::SaveTemplateToLibrary { template_id } => {
                let Some(dir) = self.config_dir.as_deref() else {
                    return;
                };
                let Some(slide) = self.editor.session.course.template(&template_id).cloned() else {
                    return;
                };
                let (layouts, media) = self.editor.template_parts(&slide);
                let slide_size = self.editor.session.course.slide_size;
                match template_library::save_template_with_layouts(
                    dir, &slide, &layouts, slide_size, &media,
                ) {
                    Ok(saved) => {
                        self.editor.set_library_templates(
                            template_library::list_templates(dir)
                                .into_iter()
                                .map(|t| coursecraft_ui_egui::LibraryTemplateEntry {
                                    id: t.id,
                                    title: t.title,
                                })
                                .collect(),
                        );
                        self.editor
                            .set_status(coursecraft_ui_egui::i18n::translate_with(
                                "Saved “{title}” to My library.",
                                &[("title", &saved.title)],
                            ));
                    }
                    Err(err) => {
                        self.editor.set_status(err);
                    }
                }
            }
            EditorRequest::InsertLibraryTemplate { id, scene, after } => {
                let Some(dir) = self.config_dir.as_deref() else {
                    return;
                };
                match template_library::load_template_with_layouts(dir, &id) {
                    Ok((slide, layouts, media)) => {
                        self.editor.insert_library_template_with_layouts(
                            slide, layouts, media, scene, after,
                        );
                    }
                    Err(err) => {
                        self.editor.set_status(err);
                    }
                }
            }
            EditorRequest::DeleteLibraryTemplate { id } => {
                let Some(dir) = self.config_dir.as_deref() else {
                    return;
                };
                match template_library::delete_template(dir, &id) {
                    Ok(()) => {
                        self.editor.set_library_templates(
                            template_library::list_templates(dir)
                                .into_iter()
                                .map(|t| coursecraft_ui_egui::LibraryTemplateEntry {
                                    id: t.id,
                                    title: t.title,
                                })
                                .collect(),
                        );
                        self.editor.set_status(coursecraft_ui_egui::tl!(
                            "Deleted template from My library."
                        ));
                    }
                    Err(err) => {
                        self.editor.set_status(err);
                    }
                }
            }
            EditorRequest::SaveAs => {
                self.begin_save_as(None, None);
            }
            EditorRequest::Quit => {
                self.guard_unsaved(PendingAction::Quit, ctx);
            }
            EditorRequest::Preview { .. } => {}
            EditorRequest::PickImage => {
                let picked = files::pick_image_file();
                if picked.is_none() {
                    // Cancelled: any pending pick waiting for this file is off.
                    self.editor.pending_image_pick = None;
                }
                if let Some(path) = picked {
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("image.png")
                        .to_string();
                    match std::fs::read(&path) {
                        Ok(bytes) => {
                            self.editor.import_image(&name, &bytes);
                        }
                        Err(error) => {
                            self.editor.pending_image_pick = None;
                            self.editor
                                .set_status(coursecraft_ui_egui::i18n::translate_with(
                                    "Couldn't read {name}: {error}",
                                    &[
                                        ("name", &coursecraft_ui_egui::i18n::ltr(&name)),
                                        ("error", &error.to_string()),
                                    ],
                                ));
                        }
                    }
                }
            }
            EditorRequest::TakeScreenshot => self.take_screenshot(crate::screenshot::take),
            EditorRequest::PickStatePictures { slide, object } => {
                self.pick_state_pictures(&slide, &object);
            }
            EditorRequest::PickFonts => self.pick_fonts(),
            EditorRequest::PickMediaFiles => self.import_media_files(),
            EditorRequest::ReplaceMediaFile { src } => self.replace_media_file(&src),
            EditorRequest::ExportMedia { src } => self.export_media_file(&src),
            EditorRequest::PickAudio => self.pick_audio(false),
            EditorRequest::PickBackgroundAudio => self.pick_audio(true),
            EditorRequest::PickResourceFile { resource } => self.pick_resource_file(&resource),
            EditorRequest::PickPlayerImage { target } => self.pick_player_image(target),
            EditorRequest::PickVideo => {
                match self.pick_video_path() {
                    Some(path) => {
                        let name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("video.mp4")
                            .to_string();
                        match std::fs::read(&path) {
                            Ok(bytes) => {
                                self.editor.import_video(&name, &bytes);
                            }
                            Err(error) => {
                                self.editor.pending_image_pick = None;
                                self.editor
                                    .set_status(coursecraft_ui_egui::i18n::translate_with(
                                        "Couldn't read {name}: {error}",
                                        &[
                                            ("name", &coursecraft_ui_egui::i18n::ltr(&name)),
                                            ("error", &error.to_string()),
                                        ],
                                    ));
                            }
                        }
                    }
                    None => {
                        // Cancelled: any pending pick waiting for this file is off.
                        self.editor.pending_image_pick = None;
                    }
                }
            }
            EditorRequest::PickLottie => self.pick_lottie(),
            EditorRequest::PickWebFile => self.pick_web_file(),
            EditorRequest::PickWebPdf => self.pick_web_pdf(),
            EditorRequest::PickWebFolder => self.pick_web_folder(),
            EditorRequest::PickCaptions => {
                if let Some(path) = files::pick_captions_file() {
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("captions.vtt")
                        .to_string();
                    match std::fs::read(&path) {
                        Ok(bytes) => {
                            self.editor.import_captions(&name, &bytes);
                        }
                        Err(error) => {
                            self.editor
                                .set_status(coursecraft_ui_egui::i18n::translate_with(
                                    "Couldn't read {name}: {error}",
                                    &[
                                        ("name", &coursecraft_ui_egui::i18n::ltr(&name)),
                                        ("error", &error.to_string()),
                                    ],
                                ))
                        }
                    }
                }
            }
            EditorRequest::PickPptx => self.start_import(PendingAction::ImportPptx, ctx),
            EditorRequest::PickScorm => self.start_import(PendingAction::ImportScorm, ctx),
            EditorRequest::PickDocument => {
                if let Some(path) = files::pick_document_file() {
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("document")
                        .to_string();
                    match std::fs::read(&path) {
                        Ok(bytes) => self.apply_document_file(&name, &bytes),
                        Err(error) => self
                            .editor
                            .set_document_error(format!("Couldn't read {name}: {error}")),
                    }
                }
            }
            EditorRequest::ExportTranslation {
                target_language,
                format,
            } => {
                self.export_translation(&target_language, format);
            }
            EditorRequest::LoadDictionary { language } => {
                self.dictionary_rx = Some(crate::dictionaries::load_in_background(
                    language,
                    self.prefs.dictionary_folder.clone(),
                    ctx.clone(),
                ));
            }
            EditorRequest::PickDictionaryFolder => {
                if let Some(folder) = files::pick_dictionary_folder() {
                    self.set_dictionary_folder(folder.to_string_lossy().into_owned());
                }
            }
            EditorRequest::ClearDictionaryFolder => {
                self.set_dictionary_folder(String::new());
            }
            EditorRequest::ImportTranslation { language } => {
                self.import_translation(language.as_deref());
            }
            EditorRequest::ImportQuestionsCsv => {
                self.import_questions_csv();
            }
            EditorRequest::ImportFeedbackCsv => {
                self.import_feedback();
            }
            EditorRequest::SaveTranslation { xliff } => {
                self.save_translation(&xliff);
            }
            EditorRequest::SaveText { text, file_name } => {
                self.save_text(&text, &file_name);
            }
            EditorRequest::ImportPlayerSettings => {
                self.import_player_settings();
            }
            EditorRequest::SaveImage {
                png,
                suggested_name,
            } => {
                self.save_image(&png, &suggested_name);
            }
            EditorRequest::Publish { standard, scope } => {
                self.start_publish(standard, scope, ctx);
            }
            EditorRequest::ExportMp4 {
                width,
                fps,
                captions,
                scope,
            } => {
                self.start_export_mp4(width, fps, captions, scope);
            }
            EditorRequest::ExportReview {
                format,
                options,
                scope,
            } => {
                self.start_export_review(format, options, scope);
            }
            EditorRequest::ShowPublished => {
                self.show_published();
            }
            EditorRequest::ShowExported => {
                self.show_exported();
            }
            EditorRequest::OpenPublishedInBrowser => {
                self.open_published_in_browser();
            }
            EditorRequest::SetAutomation(enabled) => {
                self.prefs.automation_enabled = enabled;
                if let Some(ref dir) = self.config_dir {
                    let _ = prefs::save_prefs(dir, &self.prefs);
                }
                if enabled {
                    if self.control_server.is_none() {
                        match coursecraft_control::ControlServer::start_with_waker(
                            self.config_dir.as_deref(),
                            Some(control_waker(&self.repaint_ctx)),
                        ) {
                            Ok(s) => {
                                self.editor.set_automation_port(Some(s.port()));
                                self.control_server = Some(s);
                            }
                            Err(e) => {
                                eprintln!("Warning: failed to start control server: {e}");
                                self.editor.set_automation_port(None);
                            }
                        }
                    }
                } else {
                    self.control_server = None;
                    self.editor.set_automation_port(None);
                }
            }
            EditorRequest::SetPreferences {
                autosave_minutes,
                versions_to_keep,
                default_slide,
                spell_check_as_you_type,
                spell_words,
                performance_mode,
            } => {
                self.prefs.autosave_minutes = autosave_minutes.min(prefs::MAX_AUTOSAVE_MINUTES);
                self.prefs.versions_to_keep = versions_to_keep.min(prefs::MAX_VERSIONS_TO_KEEP);
                self.prefs.spell_check_as_you_type = spell_check_as_you_type;
                self.prefs.spell_words = spell_words;
                self.prefs.performance_mode = performance_mode.into();
                self.editor.set_performance_mode(performance_mode);
                if let Some(size) = prefs::DefaultSlideSize::from_valid_size(default_slide) {
                    self.prefs.default_slide = size;
                }
                self.autosaver.interval_minutes = Some(self.prefs.autosave_minutes_clamped());
                if let Some(ref dir) = self.config_dir {
                    let _ = prefs::save_prefs(dir, &self.prefs);
                }
            }
            // Only the web editor autosaves in a browser and shows the button.
            EditorRequest::DeleteBrowserAutosaves => {}
            EditorRequest::SetAuthorName(name) => {
                // Stored trimmed, like `Editor::set_author_name`; the editor
                // keeps the text as typed while the window is open.
                self.prefs.author_name = name.trim().chars().take(512).collect::<String>();
                self.persist_prefs();
            }
            EditorRequest::SaveLayout(layout) => {
                self.prefs.set_layout(layout);
                self.persist_prefs();
            }
            EditorRequest::SetRecentCommands(ids) => {
                self.prefs.recent_commands = ids;
                self.persist_prefs();
            }
            EditorRequest::SetLanguage(setting) => {
                self.editor.set_language(&setting);
                self.prefs.language.clone_from(&self.editor.language);
                self.persist_prefs();
                ctx.request_repaint();
            }
            EditorRequest::SetTheme(theme_pref) => {
                self.prefs.theme = theme_pref.into();
                self.editor.set_theme_pref(theme_pref);
                if let Some(ref dir) = self.config_dir {
                    let _ = prefs::save_prefs(dir, &self.prefs);
                }
                let mode = self.prefs.theme.resolve(ctx);
                coursecraft_ui_egui::coursecraft_render::apply_style(ctx, mode);
            }
            EditorRequest::AiChat { purpose, request } => {
                self.start_ai(purpose, request, ctx);
            }
            EditorRequest::AiTranscribe {
                purpose,
                model,
                file_name,
                bytes,
            } => {
                self.start_ai_transcription(purpose, model, file_name, bytes, ctx);
            }
            EditorRequest::AiSpeech {
                purpose,
                model,
                voice,
                text,
            } => {
                self.start_ai_speech(purpose, model, voice, text, ctx);
            }
            EditorRequest::ElevenLabsSpeech { purpose, text } => {
                self.start_elevenlabs_speech(purpose, text, ctx);
            }
            EditorRequest::ElevenLabsVoices {
                purpose,
                page_token,
            } => {
                self.start_elevenlabs_voices(purpose, page_token, ctx);
            }
            EditorRequest::ElevenLabsModels { purpose } => {
                self.start_elevenlabs_models(purpose, ctx);
            }
            EditorRequest::ElevenLabsVoiceLookup { purpose, voice_id } => {
                self.start_elevenlabs_voice(purpose, voice_id, ctx);
            }
            EditorRequest::CancelAi(purpose) => {
                self.ai.cancel();
                self.ai_course_epoch = None;
                self.editor.set_ai_cancelled(purpose);
            }
            EditorRequest::SaveAiConfig(config) => {
                self.prefs.ai = config.as_ref().map(prefs::AiPrefs::from_config);
                if let Some(ref dir) = self.config_dir {
                    let _ = prefs::save_prefs(dir, &self.prefs);
                }
            }
            EditorRequest::SaveAiSource(source) => {
                self.save_ai_source(source);
            }
            EditorRequest::SaveElevenLabs(config) => {
                self.prefs.elevenlabs = config.as_ref().map(prefs::ElevenLabsPrefs::from_config);
                self.prefs.speech_source = self.editor.ui.speech_source.into();
                if let Some(ref dir) = self.config_dir {
                    let _ = prefs::save_prefs(dir, &self.prefs);
                }
            }
            EditorRequest::ListSystemVoices => self.start_system_voice_list(ctx),
            EditorRequest::SpeakWithSystemVoice {
                purpose,
                text,
                voice,
            } => self.start_system_speech(purpose, text, voice, ctx),
            EditorRequest::SaveSystemVoice(voice) => {
                self.prefs.system_voice = voice;
                self.persist_prefs();
            }
            EditorRequest::KokoroCheck => {
                let (install, voices) = self.kokoro.status();
                self.editor.set_kokoro_status(install, voices);
            }
            EditorRequest::KokoroDownload => self.start_kokoro_download(ctx),
            EditorRequest::KokoroCancelDownload => self.kokoro.cancel_download(),
            EditorRequest::KokoroRemove => self.remove_kokoro(),
            EditorRequest::SpeakWithKokoro {
                purpose,
                text,
                voice,
                speed,
            } => self.start_kokoro_speech(purpose, text, voice, speed, ctx),
            EditorRequest::SaveKokoroSettings { voice, speed } => {
                self.prefs.kokoro_voice = voice;
                self.prefs.kokoro_speed_percent = (speed * 100.0).round().clamp(0.0, 1000.0) as u32;
                self.persist_prefs();
            }
            EditorRequest::TranscribeCheckModels => {
                let models = self.transcribe.model_infos();
                self.editor.set_transcribe_models(models);
            }
            EditorRequest::TranscribeDownloadModel {
                model_id,
                include_aligner,
            } => self.start_transcribe_download(model_id, include_aligner, ctx),
            EditorRequest::TranscribeCancelDownload { model_id } => {
                self.transcribe.cancel_download(&model_id);
            }
            EditorRequest::TranscribeRemoveModel { model_id } => {
                self.remove_transcribe_model(model_id);
            }
            EditorRequest::SetDefaultTranscribeModel(model_id) => {
                self.prefs.default_transcribe_model.clone_from(&model_id);
                self.editor.set_default_transcribe_model(&model_id);
                self.persist_prefs();
            }
            EditorRequest::TranscribeClip {
                slide,
                object,
                media_src,
                model_id,
                script_hint,
                bytes,
            } => self.start_transcribe_clip(
                slide,
                object,
                media_src,
                model_id,
                script_hint,
                bytes,
                ctx,
            ),
            EditorRequest::CancelTranscribeClip => self.transcribe.cancel_transcribe(),
            EditorRequest::AgentDetect => {
                self.start_agent_detect(ctx);
            }
            EditorRequest::AgentAction { agent, action } => {
                self.start_agent_action(agent, action, ctx);
            }
            EditorRequest::ListSystemFonts => self.start_system_font_scan(ctx),
            EditorRequest::AddSystemFont { family, apply } => {
                self.add_system_font(&family, apply);
            }
            EditorRequest::AddWeightedSystemFont {
                family,
                weight,
                steps,
            } => {
                if let Some(index) = self.system_font_index.as_ref() {
                    self.editor
                        .apply_installed_font_weight(index, &family, weight, steps);
                }
            }
            EditorRequest::CheckForUpdates => self.check_for_updates(),
            EditorRequest::SetAutoCheckUpdates(enabled) => self.set_auto_check_updates(enabled),
            EditorRequest::SetForceCpuSpeech(force_cpu) => {
                self.set_force_cpu_speech(force_cpu);
            }
            EditorRequest::SetPreviewOnHover(enabled) => self.set_preview_choices_on_hover(enabled),
            EditorRequest::SetFlowArrows(enabled) => {
                self.prefs.flow_arrows = enabled;
                self.editor.set_flow_arrows(enabled);
                self.save_prefs();
            }
            EditorRequest::SetShowOffSlideObjects(show) => {
                self.prefs.show_off_slide_objects = show;
                self.save_prefs();
            }
            EditorRequest::SetTimelineScale(scale) => {
                self.prefs.timeline_scale = scale;
                self.save_prefs();
            }
            EditorRequest::SetPreviewDevice(device) => {
                self.prefs.preview_device = device;
                self.editor.set_preview_device(device);
                self.save_prefs();
            }
            EditorRequest::SetPreviewSettings(settings) => {
                self.prefs.preview_settings = settings;
                self.save_prefs();
            }
            EditorRequest::SetTextUnit(unit) => self.set_text_unit(unit),
            EditorRequest::SetRenderer(renderer) => {
                self.prefs.renderer = renderer;
                self.editor.set_renderer(renderer);
                self.save_prefs();
            }
            EditorRequest::CopySystemInfo => {
                self.copy_system_info(ctx);
            }
        }
    }

    /// Scan the installed font folders in the background.
    fn start_system_font_scan(&mut self, ctx: &egui::Context) {
        if self.system_fonts_rx.is_some() || self.system_font_index.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.system_fonts_rx = Some(rx);
        let repaint_ctx = ctx.clone();
        std::thread::spawn(move || {
            let index = std::sync::Arc::new(
                coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontIndex::scan_default(
                ),
            );
            let _ = tx.send(index);
            // Wake the UI only when there is a result to show, instead of
            // repainting every frame while the scan runs.
            repaint_ctx.request_repaint();
        });
    }

    /// Copy every face of an installed family into the course, warn if its
    /// maker restricts embedding, then run the queued `apply` command.
    fn add_system_font(&mut self, family: &str, apply: Option<(String, serde_json::Value)>) {
        if let Some((cmd, params)) = apply.as_ref()
            && cmd == "text.style_range"
            && let Some(weight) = params
                .get("weight")
                .and_then(serde_json::Value::as_f64)
                .and_then(coursecraft_course::normalize_weight)
        {
            if let Some(index) = self.system_font_index.as_ref() {
                self.editor.apply_installed_font_weight(
                    index,
                    family,
                    weight,
                    apply.into_iter().collect(),
                );
            }
            return;
        }
        let already_in_course = self
            .editor
            .session
            .course
            .fonts
            .iter()
            .any(|face| face.family.eq_ignore_ascii_case(family));
        let mut added = false;
        let mut restricted = false;

        if !already_in_course && let Some(index) = self.system_font_index.clone() {
            // Make room first: installed fonts tried earlier and no longer used go (#35).
            self.editor
                .free_unused_installed_fonts(family, &|name| index.find_family(name).is_some());
        }
        if !already_in_course
            && let Some(index) = self.system_font_index.as_ref()
            && let Some(found) = index.find_family(family)
        {
            restricted = found.embedding_restricted;
            for face in found.faces_by_priority() {
                let file_name = face
                    .path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("font.ttf")
                    .to_string();
                let Some(bytes) = index.load_face_bytes(face) else {
                    continue;
                };
                if self.editor.import_font(&file_name, &bytes).is_some() {
                    added = true;
                }
            }
        }

        if restricted {
            self.editor
                .set_status(coursecraft_ui_egui::RESTRICTED_FONT_NOTE.to_string());
        }
        if let Some((cmd, params)) = apply
            && (added || already_in_course)
        {
            self.editor.run(&cmd, params);
        }
    }

    fn pick_fonts(&mut self) {
        for path in files::pick_font_files() {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("font.ttf")
                .to_string();
            match std::fs::read(&path) {
                Ok(bytes) => {
                    self.editor.import_font(&name, &bytes);
                }
                Err(e) => self.set_error(format!("Failed to read {name}: {e}")),
            }
        }
    }

    pub(crate) fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped_files = ctx.input(|i| i.raw.dropped_files.clone());
        if dropped_files.is_empty() {
            return;
        }
        // egui's dropped files carry no position: use where the pointer is.
        let pointer = ctx.input(|i| i.pointer.hover_pos().or(i.pointer.latest_pos()));
        self.editor.begin_media_drop(pointer);
        // Review CSVs dropped on the window import as feedback in one batch.
        let mut feedback_paths: Vec<PathBuf> = Vec::new();
        for file in dropped_files {
            let path = file.path();
            if coursecraft_format::is_project_folder(path) {
                self.guard_unsaved(PendingAction::OpenPath(path.to_path_buf()), ctx);
                continue;
            }
            if theme_library::is_pack_file(path) {
                self.open_theme_pack_file(path.to_path_buf(), true);
                continue;
            }
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("media")
                .to_string();
            let lower = name.to_ascii_lowercase();
            if lower.ends_with(".ccraft") {
                self.guard_unsaved(PendingAction::OpenPath(path.to_path_buf()), ctx);
                continue;
            }
            if lower.ends_with(".pptx") {
                self.guard_unsaved(PendingAction::ImportPptxPath(path.to_path_buf()), ctx);
                continue;
            }
            match read_scorm_zip(path) {
                ScormZipRead::Ready(bytes) => {
                    self.guard_unsaved(
                        PendingAction::ImportScormBytes(path.to_path_buf(), bytes),
                        ctx,
                    );
                    continue;
                }
                ScormZipRead::TooLarge(_) => {
                    self.report_scorm_too_large();
                    continue;
                }
                ScormZipRead::NotScorm => {}
            }
            if lower.ends_with(".story") {
                if coursecraft_story::IMPORT_ENABLED {
                    self.guard_unsaved(PendingAction::OpenPath(path.to_path_buf()), ctx);
                } else {
                    self.editor
                        .set_document_error(coursecraft_story::IMPORT_UNAVAILABLE.to_owned());
                }
                continue;
            }
            if lower.ends_with(".csv") {
                feedback_paths.push(path.to_path_buf());
                continue;
            }
            let is_font = lower.ends_with(".ttf") || lower.ends_with(".otf");
            let is_audio = lower.ends_with(".mp3")
                || lower.ends_with(".wav")
                || lower.ends_with(".ogg")
                || lower.ends_with(".m4a");
            let is_video = coursecraft_ui_egui::is_video_file_name(&lower);
            let is_lottie = lower.ends_with(".lottie") || lower.ends_with(".json");
            let is_vtt = lower.ends_with(".vtt") || lower.ends_with(".srt");
            let is_image = lower.ends_with(".png")
                || lower.ends_with(".jpg")
                || lower.ends_with(".jpeg")
                || lower.ends_with(".webp")
                || lower.ends_with(".gif")
                || lower.ends_with(".svg")
                || lower.ends_with(".svgz")
                || lower.ends_with(".emf")
                || lower.ends_with(".wmf")
                || lower.ends_with(".bmp")
                || lower.ends_with(".ico")
                || lower.ends_with(".tif")
                || lower.ends_with(".tiff");

            if !(is_font || is_audio || is_video || is_lottie || is_vtt || is_image) {
                let msg = match path.extension().and_then(|e| e.to_str()) {
                    Some(ext) if !ext.is_empty() => {
                        format!("CourseCraft can't import .{ext} files.")
                    }
                    _ => "CourseCraft can't import this file.".to_owned(),
                };
                self.editor.set_status(msg);
                continue;
            }

            let bytes = match std::fs::read(path) {
                Ok(bytes) => bytes,
                Err(e) => {
                    self.set_error(format!("Failed to read {name}: {e}"));
                    continue;
                }
            };
            if is_font {
                self.editor.import_font(&name, &bytes);
            } else if is_audio {
                self.editor.import_audio(&name, &bytes);
            } else if is_video {
                self.editor.import_video(&name, &bytes);
            } else if is_lottie {
                self.editor.import_lottie(&name, &bytes);
            } else if is_vtt {
                if self.editor.pending_image_pick.is_none()
                    && let Some(obj_id) = self.editor.selection.object.clone()
                    && let Some(slide) = self
                        .editor
                        .session
                        .course
                        .slide(&self.editor.selection.slide)
                    && let Some((obj, _)) = slide.object(&obj_id)
                    && matches!(
                        obj.kind,
                        coursecraft_course::ObjectKind::Audio { .. }
                            | coursecraft_course::ObjectKind::Video { .. }
                    )
                {
                    self.editor.pending_image_pick =
                        Some(coursecraft_ui_egui::PendingImagePick::ReplaceObject(obj_id));
                }
                self.editor.import_captions(&name, &bytes);
            } else {
                self.editor.import_image(&name, &bytes);
            }
        }
        if !feedback_paths.is_empty() {
            self.import_feedback_paths(feedback_paths);
        }
        self.editor.end_media_drop();
    }

    fn set_dictionary_folder(&mut self, folder: String) {
        self.prefs.dictionary_folder.clone_from(&folder);
        if let Some(ref dir) = self.config_dir {
            let _ = prefs::save_prefs(dir, &self.prefs);
        }
        self.editor.set_dictionary_folder(folder);
    }

    /// Hand a dictionary that has been read to the editor.
    pub(crate) fn poll_dictionary(&mut self) {
        let Some(rx) = self.dictionary_rx.take() else {
            return;
        };
        match rx.try_recv() {
            Ok((language, loaded)) => self.editor.set_dictionary(&language, loaded),
            Err(std::sync::mpsc::TryRecvError::Empty) => self.dictionary_rx = Some(rx),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
        }
    }

    fn export_translation(&mut self, target_language: &str, format: TranslationFormat) {
        let title = self.editor.session.course.title.clone();
        let Some(path) = files::pick_xliff_save_file(&title, format) else {
            return;
        };
        if let Some(message) = self.course_output_conflict(&path) {
            self.error_modal = Some(message);
            return;
        }
        let result = self.editor.run(
            "course.export_xliff",
            serde_json::json!({ "target_language": target_language, "format": format.id() }),
        );
        if let Some(serde_json::Value::String(text)) = result {
            self.write_translation(&path, &text);
        }
    }

    fn save_translation(&mut self, xliff: &str) {
        let title = self.editor.session.course.title.clone();
        let Some(path) = files::pick_xliff_save_file(&title, TranslationFormat::Xliff12) else {
            return;
        };
        self.write_translation(&path, xliff);
    }

    /// Write an XLIFF file and report the result.
    pub(crate) fn write_translation(&mut self, path: &Path, xliff: &str) {
        if let Some(message) = self.course_output_conflict(path) {
            self.error_modal = Some(message);
            return;
        }
        match files::write_atomic(path, xliff.as_bytes()) {
            Ok(()) => self
                .editor
                .set_status(coursecraft_ui_egui::tl!("Translation file saved")),
            Err(e) => {
                self.error_modal = Some(coursecraft_ui_egui::i18n::translate_with(
                    "Failed to write translation: {error}",
                    &[("error", &e.to_string())],
                ));
            }
        }
    }

    /// Ask where to save a text file (such as the course report), then write it.
    fn save_text(&mut self, text: &str, file_name: &str) {
        let Some(path) = files::pick_text_save_file(file_name) else {
            return;
        };
        self.save_text_to(&path, text, file_name);
    }

    /// Write a text file (such as exported comments CSV or course report) to
    /// `path` and report the result.
    pub(crate) fn save_text_to(&mut self, path: &Path, text: &str, file_name: &str) {
        if let Some(message) = self.course_output_conflict(path) {
            self.error_modal = Some(message);
            return;
        }
        match files::write_atomic(path, text.as_bytes()) {
            Ok(()) => self
                .editor
                .set_status(coursecraft_ui_egui::i18n::translate_with(
                    "Saved {path}",
                    &[(
                        "path",
                        &coursecraft_ui_egui::i18n::ltr(&path.display().to_string()),
                    )],
                )),
            Err(e) => {
                self.error_modal = Some(coursecraft_ui_egui::i18n::translate_with(
                    "Failed to save {file_name}: {error}",
                    &[
                        ("file_name", &coursecraft_ui_egui::i18n::ltr(file_name)),
                        ("error", &e.to_string()),
                    ],
                ));
            }
        }
    }

    /// Ask where to save a rendered PNG, then write it.
    fn save_image(&mut self, png: &[u8], suggested_name: &str) {
        let Some(path) = files::pick_image_save_file(suggested_name) else {
            return;
        };
        self.save_image_to(&path, png);
    }

    /// Write rendered PNG bytes to `path` and report the result.
    pub(crate) fn save_image_to(&mut self, path: &Path, png: &[u8]) {
        if let Some(message) = self.course_output_conflict(path) {
            self.error_modal = Some(message);
            return;
        }
        match files::write_atomic(path, png) {
            Ok(()) => self
                .editor
                .set_status(coursecraft_ui_egui::i18n::translate_with(
                    "Saved {path}",
                    &[(
                        "path",
                        &coursecraft_ui_egui::i18n::ltr(&path.display().to_string()),
                    )],
                )),
            Err(e) => {
                self.error_modal = Some(coursecraft_ui_egui::i18n::translate_with(
                    "Failed to save image: {error}",
                    &[("error", &e.to_string())],
                ));
            }
        }
    }

    fn import_questions_csv(&mut self) {
        let Some(path) = files::pick_csv_file() else {
            return;
        };
        let csv = match std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|b| String::from_utf8(b).map_err(|e| format!("not valid UTF-8: {e}")))
        {
            Ok(text) => text,
            Err(e) => {
                self.error_modal = Some(coursecraft_ui_egui::i18n::translate_with(
                    "Failed to read the questions file: {error}",
                    &[("error", &e.to_string())],
                ));
                return;
            }
        };
        let params = serde_json::json!({ "csv": csv });
        if let Some(done) = self.editor.run("bank.import_csv", params) {
            let count = done
                .get("imported")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            self.editor.set_status(coursecraft_ui_egui::i18n::trn_count(
                usize::try_from(count).unwrap_or(usize::MAX),
                "Imported {n} question into the question bank",
                "Imported {n} questions into the question bank",
            ));
        }
    }

    /// File › Import feedback…: pick one or more review CSV files and merge
    /// them into the course comments as one undo step. Unreadable files are
    /// named in the error dialog; the rest still import.
    fn import_feedback(&mut self) {
        let Some(paths) = files::pick_feedback_csv_files() else {
            return;
        };
        self.import_feedback_paths(paths);
    }

    fn import_feedback_paths(&mut self, paths: Vec<PathBuf>) {
        let files = paths.iter().map(|path| {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            (name, std::fs::File::open(path))
        });
        if let Err(error) = self.editor.import_feedback_files(files) {
            self.error_modal = Some(error);
        }
    }

    fn import_translation(&mut self, language: Option<&str>) {
        let Some(path) = files::pick_xliff_file() else {
            return;
        };
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.error_modal = Some(coursecraft_ui_egui::i18n::translate_with(
                    "Failed to read translation: {error}",
                    &[("error", &e.to_string())],
                ));
                return;
            }
        };
        // UTF-8, or the UTF-16 a spreadsheet may save a CSV as.
        let xliff = match decode_translation_text(&bytes) {
            Ok(text) => text,
            Err(e) => {
                self.error_modal = Some(coursecraft_ui_egui::i18n::translate_with(
                    "Failed to read translation: {error}",
                    &[("error", &e.to_string())],
                ));
                return;
            }
        };
        if let Some(report) = self.editor.run(
            "course.import_xliff",
            serde_json::json!({ "xliff": xliff, "language": language }),
        ) {
            self.editor.set_translation_report(
                coursecraft_ui_egui::translation::import_report_text(&report),
            );
        }
    }

    fn import_player_settings(&mut self) {
        let Some(path) = files::pick_player_preset_file() else {
            return;
        };
        let meta = match std::fs::metadata(&path) {
            Ok(meta) => meta,
            Err(e) => {
                self.error_modal = Some(coursecraft_ui_egui::i18n::translate_with(
                    "Failed to read player preset: {error}",
                    &[("error", &e.to_string())],
                ));
                return;
            }
        };
        if meta.len() > coursecraft_course::MAX_PLAYER_PRESET_BYTES as u64 {
            self.error_modal = Some(coursecraft_ui_egui::i18n::translate_with(
                "Player preset exceeds {bytes} bytes",
                &[(
                    "bytes",
                    &coursecraft_course::MAX_PLAYER_PRESET_BYTES.to_string(),
                )],
            ));
            return;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                self.error_modal = Some(coursecraft_ui_egui::i18n::translate_with(
                    "Failed to read player preset: {error}",
                    &[("error", &e.to_string())],
                ));
                return;
            }
        };
        if text.len() > coursecraft_course::MAX_PLAYER_PRESET_BYTES {
            self.error_modal = Some(coursecraft_ui_egui::i18n::translate_with(
                "Player preset exceeds {bytes} bytes",
                &[(
                    "bytes",
                    &coursecraft_course::MAX_PLAYER_PRESET_BYTES.to_string(),
                )],
            ));
            return;
        }
        if let Err(err) = self.editor.import_player_json(&text) {
            self.error_modal = Some(err);
        }
    }

    fn report_scorm_too_large(&mut self) {
        let mib = coursecraft_scorm_import::Limits::default().max_total_bytes / (1024 * 1024);
        let msg = coursecraft_ui_egui::i18n::translate_with(
            "SCORM package is too large to import (over {mib} MiB).",
            &[("mib", &mib.to_string())],
        );
        self.editor.ui.last_error = Some((msg.clone(), self.editor.ui.current_time));
        self.editor.ui.error_history.push(msg);
    }

    fn spawn_scorm_import_job<F>(&mut self, work: F)
    where
        F: FnOnce() -> Result<coursecraft_scorm_import::Imported, crate::ScormImportJobError>
            + Send
            + 'static,
    {
        if self.scorm_import_job_rx.is_some() {
            self.editor.set_status(coursecraft_ui_egui::tl!(
                "A SCORM import is already running."
            ));
            return;
        }
        self.editor
            .set_status(coursecraft_ui_egui::tl!("Importing SCORM package…"));
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = std::sync::Arc::clone(&self.repaint_ctx);
        match std::thread::Builder::new()
            .name("coursecraft-scorm-import".to_string())
            .spawn(move || {
                let _ = tx.send(work());
                if let Ok(guard) = repaint.lock()
                    && let Some(ctx) = guard.as_ref()
                {
                    ctx.request_repaint();
                }
            }) {
            Ok(_) => {
                self.scorm_import_job_rx = Some(rx);
            }
            Err(e) => {
                let msg = coursecraft_ui_egui::i18n::translate_with(
                    "Failed to start SCORM import: {error}",
                    &[("error", &e.to_string())],
                );
                self.editor.ui.last_error = Some((msg.clone(), self.editor.ui.current_time));
                self.editor.ui.error_history.push(msg);
            }
        }
    }

    pub(crate) fn start_import_scorm_bytes(&mut self, bytes: Vec<u8>, title: String) {
        self.spawn_scorm_import_job(move || {
            coursecraft_scorm_import::import_scorm(&bytes, &title)
                .map_err(crate::ScormImportJobError::Import)
        });
    }

    fn import_scorm_file(&mut self, path: &Path) {
        let max_bytes = coursecraft_scorm_import::Limits::default().max_total_bytes;
        let meta = match std::fs::metadata(path) {
            Ok(meta) => meta,
            Err(e) => {
                let msg = coursecraft_ui_egui::i18n::translate_with(
                    "Failed to read SCORM package: {error}",
                    &[("error", &e.to_string())],
                );
                self.editor.ui.last_error = Some((msg.clone(), self.editor.ui.current_time));
                self.editor.ui.error_history.push(msg);
                return;
            }
        };
        if meta.len() > max_bytes {
            self.report_scorm_too_large();
            return;
        }
        let path_buf = path.to_path_buf();
        let title = import_title(path);
        self.spawn_scorm_import_job(move || {
            let bytes = std::fs::read(&path_buf)
                .map_err(|e| crate::ScormImportJobError::Read(e.to_string()))?;
            coursecraft_scorm_import::import_scorm(&bytes, &title)
                .map_err(crate::ScormImportJobError::Import)
        });
    }

    fn import_pptx_file(&mut self, path: &Path) {
        let title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported course");
        match std::fs::read(path) {
            Ok(bytes) => {
                self.finish_import_pptx(&bytes, title);
            }
            Err(e) => {
                let msg = format!("Failed to read PowerPoint file: {e}");
                self.editor.ui.last_error = Some((msg.clone(), self.editor.ui.current_time));
                self.editor.ui.error_history.push(msg);
            }
        }
    }

    /// The refusal to show when a picked publish or export destination is the
    /// open course itself (by path or by file identity, such as a hard link):
    /// writing there would overwrite the course the person is editing.
    pub(crate) fn course_output_conflict(&self, out: &Path) -> Option<String> {
        let project = self.project.path.as_deref()?;
        if coursecraft_publish::output_conflicts_with_course(project, out) {
            Some(
                coursecraft_ui_egui::tl!(
                    "That destination is the course file itself. Choose another file."
                )
                .to_owned(),
            )
        } else {
            None
        }
    }

    /// Ask for a destination and start a background publish. Never changes the session.
    fn start_publish(
        &mut self,
        standard: coursecraft_ui_egui::PublishStandard,
        scope: coursecraft_course::PublishScope,
        ctx: &egui::Context,
    ) {
        if self.publish_worker.is_some() {
            return;
        }
        let course = match self.editor.course_to_publish(&scope) {
            Ok(course) => course,
            Err(err) => {
                self.editor.set_publish_failure(err);
                return;
            }
        };
        let title = self.editor.publish_file_title(&course);
        let extension = publish::package_standard(standard).extension();
        let Some(path) = files::pick_publish_save_file(&title, standard.file_stem(), extension)
        else {
            return;
        };
        if let Some(message) = self.course_output_conflict(&path) {
            self.editor.set_publish_failure(message);
            return;
        }
        let media = self.editor.media().to_vec();
        let job = publish::PublishJob {
            course,
            media,
            standard: publish::package_standard(standard),
            player: player_bundle::player_files(),
            out: path,
        };
        self.editor.set_publish_busy();
        let repaint = ctx.clone();
        self.publish_worker = Some(publish::PublishWorker::spawn(
            job,
            self.system_font_index.clone(),
            move || repaint.request_repaint(),
        ));
    }

    /// Poll the background publish: show its progress, pass on Cancel, and show the result.
    /// Never waits; the worker requests a repaint when there is news.
    pub(crate) fn poll_publish(&mut self, ctx: &egui::Context) {
        let Some(worker) = self.publish_worker.take() else {
            return;
        };
        if self.editor.publish_cancel_requested() {
            worker.cancel();
        }
        match worker.try_finish() {
            Some(publish::PublishFinish::Done(outcome)) => {
                let name = outcome
                    .path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("course.zip")
                    .to_string();
                self.published_path = Some(outcome.path);
                self.editor.set_publish_success_with_fonts(
                    name,
                    outcome.bytes,
                    outcome.embedded_fonts,
                    outcome.font_warnings,
                    outcome.pending_save_fonts,
                );
            }
            Some(publish::PublishFinish::Failed(message)) => {
                self.editor.set_publish_failure(message);
            }
            Some(publish::PublishFinish::Cancelled) => {
                self.editor.set_publish_cancelled();
            }
            None => {
                if let Some(report) = worker.latest_progress() {
                    self.editor
                        .set_publish_progress_info(publish::progress_info(&report));
                }
                self.publish_worker = Some(worker);
                // A safety net in case a worker repaint is missed; progress repaints come
                // from the worker itself.
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
        }
    }

    /// List the installed voices in the background.
    fn start_system_voice_list(&mut self, ctx: &egui::Context) {
        if self.system_voices_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.system_voices_rx = Some(rx);
        let repaint_ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::system_speech::list_voices(
                crate::system_speech::Backend::current(),
            ));
            repaint_ctx.request_repaint();
        });
    }

    /// Hand a finished voice list to the Narration from Text window.
    pub(crate) fn poll_system_voices(&mut self) {
        let Some(rx) = self.system_voices_rx.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(result) => self.editor.set_system_voices_result(result),
            Err(std::sync::mpsc::TryRecvError::Empty) => self.system_voices_rx = Some(rx),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.editor.set_system_voices_result(Err(
                    "Couldn't read the voices on this computer.".to_string(),
                ));
            }
        }
    }

    /// Start the Kokoro download. Only ever called from the author's click.
    fn start_kokoro_download(&mut self, ctx: &egui::Context) {
        let repaint_ctx = ctx.clone();
        match self
            .kokoro
            .start_download(std::sync::Arc::new(move || repaint_ctx.request_repaint()))
        {
            Ok(()) => {
                self.editor.set_kokoro_error(None);
                self.editor
                    .set_kokoro_download_progress(0, crate::kokoro_download::total_bytes());
            }
            Err(message) => {
                let (install, voices) = self.kokoro.status();
                self.editor.set_kokoro_status(install, voices);
                self.editor.set_kokoro_error(Some(message));
            }
        }
    }

    /// Delete the Kokoro files. Never while a download or a narration runs.
    fn remove_kokoro(&mut self) {
        let result = if self.ai.is_pending() {
            Err("Wait for the audio to finish first.".to_string())
        } else {
            crate::kokoro_speech::evict_cached_model();
            self.kokoro.remove()
        };
        let (install, voices) = self.kokoro.status();
        self.editor.set_kokoro_status(install, voices);
        self.editor.set_kokoro_error(result.err());
    }

    /// Start downloading an offline transcription model. Only ever called
    /// from the author's click in the download dialog.
    fn start_transcribe_download(
        &mut self,
        model_id: String,
        include_aligner: bool,
        ctx: &egui::Context,
    ) {
        let repaint_ctx = ctx.clone();
        match self.transcribe.start_download(
            &model_id,
            include_aligner,
            std::sync::Arc::new(move || repaint_ctx.request_repaint()),
        ) {
            Ok(()) => {
                self.editor.set_transcribe_error(None);
                let models = self.transcribe.model_infos();
                self.editor.set_transcribe_models(models);
            }
            Err(message) => {
                self.editor.set_transcribe_error(Some(message));
            }
        }
    }

    /// Delete a downloaded transcription model. Never while it downloads or
    /// transcribes; the editor's list and the saved default follow suit.
    fn remove_transcribe_model(&mut self, model_id: String) {
        match self.transcribe.remove_model(&model_id) {
            Ok(()) => {
                if self.prefs.default_transcribe_model == model_id {
                    self.prefs.default_transcribe_model.clear();
                    self.editor.set_default_transcribe_model("");
                    self.persist_prefs();
                }
                let models = self.transcribe.model_infos();
                self.editor.set_transcribe_models(models);
                self.editor.set_transcribe_error(None);
            }
            Err(message) => self.editor.set_transcribe_error(Some(message)),
        }
    }

    /// Start transcribing one clip on the background worker. The dialog has
    /// already recorded the editor's active job, so a synchronous refusal is
    /// delivered through the same finish path as a worker error.
    #[allow(clippy::too_many_arguments)]
    fn start_transcribe_clip(
        &mut self,
        slide: String,
        object: String,
        media_src: String,
        model_id: String,
        script_hint: Option<String>,
        bytes: std::sync::Arc<[u8]>,
        ctx: &egui::Context,
    ) {
        let epoch = self.editor.course_epoch();
        let repaint_ctx = ctx.clone();
        let language = self.editor.session.course.main_language().to_owned();
        if let Err(message) = self.transcribe.start_transcribe(
            &slide,
            &object,
            &media_src,
            &model_id,
            script_hint,
            &language,
            bytes,
            epoch,
            std::sync::Arc::new(move || repaint_ctx.request_repaint()),
        ) {
            self.editor
                .finish_transcribe_clip(&slide, &object, &media_src, epoch, Err(message));
        }
    }

    /// Make narration audio with the downloaded Kokoro voice.
    fn start_kokoro_speech(
        &mut self,
        purpose: AiPurpose,
        text: String,
        voice: String,
        speed: f32,
        ctx: &egui::Context,
    ) {
        self.cancel_stale_ai();
        let Some(model_dir) = self.kokoro.model_dir() else {
            let (install, voices) = self.kokoro.status();
            self.editor.set_kokoro_status(install, voices);
            self.editor
                .set_audio_result(purpose, Err("Download the Kokoro voice first.".to_string()));
            return;
        };
        let now = ctx.input(|input| input.time);
        let repaint_ctx = ctx.clone();
        match self.ai.begin_kokoro_speech(
            purpose.clone(),
            model_dir,
            text,
            voice,
            speed,
            now,
            move || {
                repaint_ctx.request_repaint();
            },
        ) {
            Ok(()) => self.record_ai_epoch(&purpose),
            Err(message) => self.editor.set_audio_result(purpose, Err(message)),
        }
    }

    /// Once a frame: the download bar, narration progress, and idle model eviction.
    pub(crate) fn poll_kokoro(&mut self, ctx: &egui::Context) {
        self.kokoro.poll(&mut self.editor);
        let progress = self.ai.kokoro_progress();
        if progress != self.editor.ui.kokoro.progress {
            self.editor.set_kokoro_progress(progress);
        }
        self.drain_kokoro_preview_chunks(ctx);
        if !self.ai.is_pending()
            && let Some(remaining) = crate::kokoro_speech::evict_if_idle(std::time::Instant::now())
        {
            ctx.request_repaint_after(remaining);
        }
    }

    /// Once a frame: model downloads, clip transcription progress, and idle model eviction.
    pub(crate) fn poll_transcribe(&mut self, ctx: &egui::Context) {
        if let Some(remaining) = self.transcribe.poll(&mut self.editor) {
            ctx.request_repaint_after(remaining);
        }
    }

    /// Make narration audio with a voice installed on this computer.
    fn start_system_speech(
        &mut self,
        purpose: AiPurpose,
        text: String,
        voice: String,
        ctx: &egui::Context,
    ) {
        self.cancel_stale_ai();
        let now = ctx.input(|input| input.time);
        let repaint_ctx = ctx.clone();
        match self
            .ai
            .begin_system_speech(purpose.clone(), text, voice, now, move || {
                repaint_ctx.request_repaint();
            }) {
            Ok(()) => self.record_ai_epoch(&purpose),
            Err(message) => self.editor.set_audio_result(purpose, Err(message)),
        }
    }

    /// Hand an installed-font index to the editor: the font lists, the provider that
    /// draws installed fonts, and the cached index.
    pub(crate) fn install_system_fonts(
        &mut self,
        index: std::sync::Arc<
            coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontIndex,
        >,
    ) {
        self.editor.ui.system_fonts = Some(
            index
                .families()
                .iter()
                .map(|family| coursecraft_ui_egui::SystemFontChoice {
                    name: family.name.clone(),
                    embedding_restricted: family.embedding_restricted,
                })
                .collect(),
        );
        let provider: std::sync::Arc<dyn coursecraft_ui_egui::SystemFontProvider> =
            std::sync::Arc::new(coursecraft_ui_egui::IndexFontProvider(
                std::sync::Arc::clone(&index),
            ));
        self.editor.set_system_font_provider(Some(provider));
        self.system_font_index = Some(index);
    }

    /// Poll the background font scan and hand its result to the editor.
    pub(crate) fn poll_system_fonts(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.system_fonts_rx.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(index) => {
                self.install_system_fonts(index);
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                // The scan thread calls request_repaint() when it sends, so
                // there is no need to wake the UI on every polling frame.
                self.system_fonts_rx = Some(rx);
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.editor.ui.system_fonts = Some(Vec::new());
            }
        }
    }

    /// Reveal the last published zip in the system file browser.
    fn show_published(&mut self) {
        let Some(path) = self.published_path.clone() else {
            self.editor
                .set_publish_status(Some("There is no published file to show.".to_string()));
            return;
        };
        match reveal_in_folder(&path) {
            Ok(()) => self.editor.set_publish_status(None),
            Err(message) => self.editor.set_publish_status(Some(message)),
        }
    }

    /// Reveal the last exported video or review document in the system file browser.
    fn show_exported(&mut self) {
        let Some(path) = self.exported_path.clone() else {
            self.editor.set_status(coursecraft_ui_egui::tl!(
                "There is no exported file to show."
            ));
            return;
        };
        if let Err(message) = reveal_in_folder(&path) {
            self.editor.set_status(message);
        }
    }

    /// Serve the last published zip on a local server and open it in the browser.
    fn open_published_in_browser(&mut self) {
        let Some(path) = self.published_path.clone() else {
            self.editor
                .set_publish_status(Some("There is no published file to open.".to_string()));
            return;
        };
        // Drop any previous server before starting the replacement.
        self.preview_server = None;
        let server = match preview_server::PreviewServer::start_from_file(&path) {
            Ok(server) => server,
            Err(message) => {
                self.editor.set_publish_status(Some(message));
                return;
            }
        };
        let url = server.url();
        self.preview_server = Some(server);
        match preview_server::open_url_in_browser(&url) {
            Ok(()) => self.editor.set_publish_status(None),
            Err(message) => self.editor.set_publish_status(Some(message)),
        }
    }

    /// Ask for a destination and start a background MP4 export. Never changes the session.
    fn start_export_mp4(
        &mut self,
        width: u32,
        fps: u32,
        captions: coursecraft_ui_egui::VideoCaptions,
        scope: coursecraft_course::PublishScope,
    ) {
        if self.export_rx.is_some() || self.pending_caption_replace.is_some() {
            return;
        }
        let course = match self.editor.course_to_export(&scope) {
            Ok(course) => course,
            Err(err) => {
                self.editor.ui.export_status = Some(err);
                return;
            }
        };
        let title = course.title.clone();
        let Some(path) = self.pick_export_path(&title) else {
            return;
        };
        if let Some(message) = self.course_output_conflict(&path) {
            self.editor.ui.export_status = Some(message);
            return;
        }
        let media = self.editor.media().to_vec();
        let replaces_captions = captions == coursecraft_ui_egui::VideoCaptions::File
            && coursecraft_export::existing_caption_file(&path).is_some();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let job = export::ExportMp4Job {
            course,
            media,
            out: path,
            width,
            fps,
            captions,
            replace_captions: false,
            cancel,
        };
        if replaces_captions {
            self.pending_caption_replace = Some(job);
        } else {
            self.run_export_mp4_job(job);
        }
    }

    /// Ask before a video export replaces the caption file beside the video.
    pub(crate) fn ask_replace_captions(&mut self, ctx: &egui::Context, esc: bool) {
        let Some(job) = &self.pending_caption_replace else {
            return;
        };
        let name = job
            .out
            .with_extension("srt")
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let title = coursecraft_ui_egui::i18n::translate_with(
            "Replace {name}?",
            &[("name", &coursecraft_ui_egui::i18n::ltr(&name))],
        );
        let answer = coursecraft_ui_egui::dialog::confirm_blocking(
            ctx,
            egui::Id::unique("replace_caption_file_modal"),
            &title,
            coursecraft_ui_egui::tl!(
                "A caption file with this name is already beside the video. Exporting replaces it."
            ),
            coursecraft_ui_egui::dialog::Actions::cancel_and(coursecraft_ui_egui::tl!("Replace")),
        );
        match answer {
            Some(coursecraft_ui_egui::dialog::Action::Primary) => {
                self.answer_replace_captions(true);
            }
            Some(_) => self.answer_replace_captions(false),
            None if esc => self.answer_replace_captions(false),
            None => {}
        }
    }

    /// Start the waiting video export, or drop it and write nothing.
    pub(crate) fn answer_replace_captions(&mut self, replace: bool) {
        if let Some(mut job) = self.pending_caption_replace.take()
            && replace
        {
            job.replace_captions = true;
            self.run_export_mp4_job(job);
        }
    }

    /// Run a video export in the background.
    fn run_export_mp4_job(&mut self, job: export::ExportMp4Job) {
        let cancel = std::sync::Arc::clone(&job.cancel);
        let (tx, rx) = std::sync::mpsc::channel();
        self.export_rx = Some(rx);
        self.editor.ui.export_status = None;
        self.editor.ui.export_job = Some(coursecraft_ui_egui::ExportJobView {
            slide_index: 0,
            slide_total: 1,
            frames: 0,
            cancel,
        });
        std::thread::spawn(move || {
            let mut progress = |p: &coursecraft_export::ExportProgress| {
                let _ = tx.send(export::ExportUpdate::Progress(*p));
            };
            let result = export::run_export_job(job, &mut progress);
            let _ = tx.send(export::ExportUpdate::Finished(result));
        });
    }

    /// The save dialog seam, so tests never open a native dialog.
    fn pick_export_path(&mut self, title: &str) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(path) = self.test_export_path.take() {
            return Some(path);
        }
        export::pick_export_save_file(title)
    }

    /// Ask for a destination and start a background PDF or Word export.
    fn start_export_review(
        &mut self,
        format: coursecraft_ui_egui::ReviewFormat,
        options: coursecraft_ui_egui::ReviewOptionsView,
        scope: coursecraft_course::PublishScope,
    ) {
        if self.export_review_rx.is_some() {
            return;
        }
        let course = match self.editor.course_to_export(&scope) {
            Ok(course) => course,
            Err(err) => {
                self.editor.ui.export_status = Some(err);
                return;
            }
        };
        let title = course.title.clone();
        let Some(path) = self.pick_review_export_path(&title, format) else {
            return;
        };
        if let Some(message) = self.course_output_conflict(&path) {
            self.editor.ui.export_status = Some(message);
            return;
        }
        let media = self.editor.media().to_vec();
        let job = export::ExportReviewJob {
            course,
            media,
            out: path,
            format,
            options,
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.export_review_rx = Some(rx);
        self.editor.ui.export_status = None;
        std::thread::spawn(move || {
            let _ = tx.send(export::run_export_review_job(job));
        });
    }

    /// The review save dialog seam, so tests never open a native dialog.
    fn pick_review_export_path(
        &mut self,
        title: &str,
        format: coursecraft_ui_egui::ReviewFormat,
    ) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(path) = self.test_export_path.take() {
            return Some(path);
        }
        export::pick_review_save_file(title, format)
    }

    /// Poll the background export, requesting repaints until it finishes.
    pub(crate) fn poll_export(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.export_rx.take() else {
            return;
        };
        loop {
            match rx.try_recv() {
                Ok(export::ExportUpdate::Progress(progress)) => {
                    if let Some(job) = &mut self.editor.ui.export_job {
                        job.slide_index = progress.slide_index;
                        job.slide_total = progress.slide_total;
                        job.frames = progress.frames_written;
                    }
                }
                Ok(export::ExportUpdate::Finished(result)) => {
                    self.finish_export(result);
                    ctx.request_repaint();
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.export_rx = Some(rx);
                    // The progress bar is waiting on a background job; a
                    // one-second poll is enough and keeps idle frames quiet.
                    ctx.request_repaint_after(std::time::Duration::from_secs(1));
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.finish_export(Err(
                        "Exporting stopped unexpectedly. Try again.".to_string()
                    ));
                    return;
                }
            }
        }
    }

    /// Show a finished export in the status bar, or its error.
    pub(crate) fn finish_export(&mut self, result: Result<export::ExportMp4Outcome, String>) {
        self.editor.ui.export_job = None;
        match result {
            Ok(outcome) => {
                let name = outcome
                    .path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("video.mp4")
                    .to_string();
                let seconds = outcome.report.duration_ms / 1000;
                let skipped = outcome.report.skipped_questions.len();
                let questions = if skipped == 1 {
                    "question"
                } else {
                    "questions"
                };
                let mut message = format!(
                    "Exported {name} ({}:{:02}, {skipped} {questions} skipped)",
                    seconds / 60,
                    seconds % 60
                );
                if let Some(file) = outcome
                    .report
                    .caption_file
                    .as_deref()
                    .and_then(Path::file_name)
                    .and_then(|n| n.to_str())
                {
                    message.push_str(&format!(", captions in {file}"));
                }
                for warning in &outcome.report.warnings {
                    message.push_str(&format!(". {warning}"));
                }
                self.exported_path = Some(outcome.path);
                self.editor.set_export_report(message);
            }
            Err(message) => self.set_error(message),
        }
    }

    /// Poll a background PDF or Word export, requesting repaints until it finishes.
    pub(crate) fn poll_export_review(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.export_review_rx.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(result) => {
                self.finish_export_review(result);
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.export_review_rx = Some(rx);
                // Waiting on a background job: check at most once a second.
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.finish_export_review(Err(
                    "Exporting the review document stopped unexpectedly. Try again.".to_string(),
                ));
            }
        }
    }

    /// Find out on a worker thread whether the system has a picker: asking the desktop may
    /// start one of its services. Until then the control goes by what is known at once.
    pub(crate) fn probe_screenshots<F>(&mut self, probe: F)
    where
        F: FnOnce() -> coursecraft_ui_egui::ScreenshotSupport + Send + 'static,
    {
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = std::sync::Arc::clone(&self.repaint_ctx);
        let spawned = std::thread::Builder::new()
            .name("coursecraft-screenshot-probe".to_string())
            .spawn(move || {
                let _ = tx.send(probe());
                if let Ok(guard) = repaint.lock()
                    && let Some(ctx) = guard.as_ref()
                {
                    ctx.request_repaint();
                }
            });
        if spawned.is_ok() {
            self.screenshot_probe_rx = Some(rx);
        }
    }

    /// Open the system's screenshot picker on a worker thread. Asking again replaces a
    /// picker that never answered: only the newest answer is used.
    pub(crate) fn take_screenshot<F>(&mut self, take: F)
    where
        F: FnOnce() -> crate::screenshot::Outcome + Send + 'static,
    {
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = std::sync::Arc::clone(&self.repaint_ctx);
        let spawned = std::thread::Builder::new()
            .name("coursecraft-screenshot".to_string())
            .spawn(move || {
                let _ = tx.send(take());
                if let Ok(guard) = repaint.lock()
                    && let Some(ctx) = guard.as_ref()
                {
                    ctx.request_repaint();
                }
            });
        match spawned {
            Ok(_) => self.screenshot_rx = Some((self.editor.course_epoch(), rx)),
            Err(e) => self.report_screenshot_error(&e.to_string()),
        }
    }

    /// Insert the picture the system's picker gave back. Cancelling changes nothing.
    pub(crate) fn poll_screenshot(&mut self) {
        if let Some(rx) = self.screenshot_probe_rx.as_ref() {
            match rx.try_recv() {
                Ok(support) => {
                    self.editor.set_screenshot_support(support);
                    self.screenshot_probe_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.screenshot_probe_rx = None;
                }
            }
        }
        // The answer waits while a save runs: nothing may change the course then.
        if self.is_saving() {
            return;
        }
        let Some((asked_for, rx)) = self.screenshot_rx.as_ref() else {
            return;
        };
        let same_course =
            *asked_for == self.editor.course_epoch() && self.editor.ui.has_loaded_course;
        let outcome = match rx.try_recv() {
            Ok(outcome) => outcome,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err("the picker stopped".to_string())
            }
        };
        self.screenshot_rx = None;
        match outcome {
            Ok(Some(png)) if same_course => {
                self.editor.insert_screenshot(&png);
            }
            // Another course was opened, or this one closed, while the picker was open.
            Ok(Some(_)) => self.editor.set_status(coursecraft_ui_egui::tl!(
                "The screenshot wasn't added: the course it was for is no longer open."
            )),
            Ok(None) => {}
            Err(error) => self.report_screenshot_error(&error),
        }
    }

    fn report_screenshot_error(&mut self, error: &str) {
        self.set_error(coursecraft_ui_egui::i18n::translate_with(
            "Couldn't take a screenshot: {error}",
            &[("error", &coursecraft_ui_egui::i18n::ltr(error))],
        ));
    }

    /// Poll a background SCORM import, requesting repaints until it finishes.
    pub(crate) fn poll_scorm_import(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.scorm_import_job_rx.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(result) => {
                let mapped = result.map_err(|err| match err {
                    crate::ScormImportJobError::Read(e) => {
                        coursecraft_ui_egui::i18n::translate_with(
                            "Failed to read SCORM package: {error}",
                            &[("error", &e)],
                        )
                    }
                    crate::ScormImportJobError::Import(e) => {
                        coursecraft_ui_egui::i18n::translate_with(
                            "Failed to import SCORM package: {error}",
                            &[("error", &e.to_string())],
                        )
                    }
                });
                self.apply_import_scorm(mapped);
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.scorm_import_job_rx = Some(rx);
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.apply_import_scorm(Err(coursecraft_ui_egui::tl!(
                    "SCORM import stopped unexpectedly. Try again."
                )
                .to_string()));
            }
        }
    }

    /// Show a finished review export in the status bar, or its error.
    pub(crate) fn finish_export_review(&mut self, result: Result<PathBuf, String>) {
        match result {
            Ok(path) => {
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("review document")
                    .to_string();
                self.exported_path = Some(path);
                self.editor.set_export_report(format!("Exported {name}"));
            }
            Err(message) => self.set_error(message),
        }
    }

    /// Start an agent detection pass on a background thread.
    fn start_agent_detect(&mut self, ctx: &egui::Context) {
        if self.agents.is_pending() {
            return;
        }
        let host: std::sync::Arc<dyn agents::AgentHost> =
            std::sync::Arc::new(agents::SystemAgentHost);
        let env = agents::AgentEnv::from_system(self.editor.agent_exe_path.clone());
        let repaint_ctx = ctx.clone();
        self.agents.detect(host, env, move || {
            repaint_ctx.request_repaint();
        });
    }

    /// Start one agent action on a background thread.
    fn start_agent_action(
        &mut self,
        agent: coursecraft_ai::agents::AgentId,
        action: coursecraft_ai::agents::AgentAction,
        ctx: &egui::Context,
    ) {
        if self.agents.is_pending() {
            self.editor.set_agent_action_result(
                agent,
                Err("Another agent check is still running. Try again.".to_string()),
            );
            return;
        }
        let host: std::sync::Arc<dyn agents::AgentHost> =
            std::sync::Arc::new(agents::SystemAgentHost);
        let env = agents::AgentEnv::from_system(self.editor.agent_exe_path.clone());
        let repaint_ctx = ctx.clone();
        self.agents.run_action(host, env, agent, action, move || {
            repaint_ctx.request_repaint();
        });
    }

    /// Hand a finished agent check or action back to the editor.
    pub(crate) fn poll_agents(&mut self, ctx: &egui::Context) {
        if let Some(message) = self.agents.poll() {
            match message {
                agents::AgentMessage::Statuses(statuses) => {
                    self.editor.set_agent_statuses(statuses);
                }
                agents::AgentMessage::ActionResult(agent, result) => {
                    self.editor.set_agent_action_result(agent, result);
                }
                agents::AgentMessage::Stopped => {
                    let statuses = coursecraft_ai::agents::AgentId::ALL
                        .into_iter()
                        .map(|id| {
                            (
                                id,
                                coursecraft_ai::agents::AgentStatus::Problem(
                                    "The agent check stopped unexpectedly. Try again.".to_string(),
                                ),
                            )
                        })
                        .collect();
                    self.editor.set_agent_statuses(statuses);
                }
            }
        }
        if self.agents.is_pending() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    pub(crate) fn save_prefs(&self) {
        if let Some(ref dir) = self.config_dir {
            let _ = prefs::save_prefs(dir, &self.prefs);
        }
    }

    /// Persist the automatic update check preference.
    fn set_auto_check_updates(&mut self, enabled: bool) {
        self.prefs.auto_check_updates = enabled;
        self.editor.set_auto_check_updates(enabled);
        self.save_prefs();
    }

    /// Persist the force-CPU-for-speech-models setting and apply it at
    /// once: warm transcription models reload on the new device, and the
    /// cached Kokoro voice is dropped (it loads on the CPU either way
    /// until its Metal output is within tolerance; see `coursecraft-kokoro`).
    fn set_force_cpu_speech(&mut self, force_cpu: bool) {
        self.prefs.speech_force_cpu = force_cpu;
        self.editor.set_force_cpu_speech(force_cpu);
        self.transcribe.set_force_cpu_speech(force_cpu);
        crate::kokoro_speech::evict_cached_model();
        self.save_prefs();
    }

    /// Help › Copy System Info. The first click starts the one-time OS check; the text is
    /// copied at once either way.
    fn copy_system_info(&mut self, ctx: &egui::Context) {
        crate::system_info::start_os_arch_probe();
        let pending = crate::system_info::probe_pending();
        ctx.copy_text(crate::system_info::collect_text());
        self.editor.set_status(if pending {
            coursecraft_ui_egui::tl!(
                "Copied system info. The emulation check is still running: click again in a moment."
            )
        } else {
            coursecraft_ui_egui::tl!("Copied system info")
        });
    }

    /// Persist the unit font sizes are shown in.
    fn set_text_unit(&mut self, unit: coursecraft_ui_egui::text_units::TextUnit) {
        self.prefs.text_unit = unit;
        self.editor.set_text_unit(unit);
        self.save_prefs();
    }

    /// Persist whether hovering gallery and picker choices previews them live on the slide.
    fn set_preview_choices_on_hover(&mut self, enabled: bool) {
        self.prefs.preview_choices_on_hover = enabled;
        self.editor.set_preview_choices_on_hover(enabled);
        self.save_prefs();
    }
}

impl EditorApp {
    /// The theme pack requests; others are handed back.
    fn handle_theme_request(
        &mut self,
        req: EditorRequest,
        ctx: &egui::Context,
    ) -> Option<EditorRequest> {
        match req {
            EditorRequest::PickThemePack => {
                if let Some(path) = self.pick_theme_pack_path() {
                    self.open_theme_pack_file(path, true);
                }
            }
            EditorRequest::LoadThemePack { key } => {
                if let Some(path) = self.theme_pack_path(&key) {
                    self.open_theme_pack_file(path, false);
                }
            }
            EditorRequest::SaveThemePack {
                file_name,
                bytes,
                target,
            } => self.save_theme_pack(file_name, bytes, target),
            EditorRequest::ExportThemePack { key } => self.export_theme_pack(&key),
            EditorRequest::RenameThemePack { key, name } => {
                if let Some(dir) = self.config_dir.as_deref() {
                    self.theme_packs.rename_in_library(dir, key, name);
                }
            }
            EditorRequest::DeleteThemePack { key } => {
                self.change_theme_library(|library| library.delete(&key));
            }
            EditorRequest::ShowThemePack { key } => {
                if let Some(path) = self.theme_pack_path(&key)
                    && let Err(e) = reveal_in_folder(&path)
                {
                    self.editor.set_status(e);
                }
            }
            EditorRequest::RefreshThemePacks => self.scan_theme_packs(),
            EditorRequest::NewCourseWithThemePack => {
                // Offered on the start page only, where no course is open yet.
                if !self.editor.has_loaded_course() {
                    self.execute_pending_action(PendingAction::New, ctx);
                    self.editor.apply_open_theme_pack();
                }
            }
            other => return Some(other),
        }
        None
    }

    fn pick_theme_pack_path(&mut self) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(path) = self.test_open_path.take() {
            return Some(path);
        }
        files::pick_theme_pack_file()
    }

    fn pick_theme_pack_save_path(&mut self, file_name: &str) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(path) = self.test_save_as_path.take() {
            return Some(path);
        }
        files::pick_theme_pack_save_file(file_name)
    }

    /// Epoch key for background theme pack opens: `Some(epoch)` for a loaded course,
    /// `None` on the start page.
    fn theme_pack_epoch(&self) -> Option<u64> {
        self.editor
            .has_loaded_course()
            .then(|| self.editor.course_epoch())
    }

    /// Read and check a pack away from the interface, then show it.
    fn open_theme_pack_file(&mut self, path: PathBuf, from_file: bool) {
        self.theme_packs
            .open(path, from_file, self.theme_pack_epoch());
    }

    fn theme_pack_path(&mut self, key: &str) -> Option<PathBuf> {
        let path = self
            .config_dir
            .as_deref()
            .and_then(|dir| theme_library::pack_path(dir, key));
        if path.is_none() {
            self.editor.set_status(coursecraft_ui_egui::tl!(
                "That theme pack is not in the folder any more."
            ));
        }
        path
    }

    pub(crate) fn scan_theme_packs(&mut self) {
        if let Some(dir) = self.config_dir.as_deref() {
            self.theme_packs.scan(dir);
        }
    }

    /// Delete a library file, then look at the folder again.
    fn change_theme_library(
        &mut self,
        change: impl FnOnce(&theme_library::Library<'_>) -> Result<(), String>,
    ) {
        let Some(dir) = self.config_dir.as_deref() else {
            return;
        };
        if let Err(e) = change(&self.theme_packs.library(dir)) {
            self.editor.show_theme_pack_error(e);
        }
        self.scan_theme_packs();
    }

    fn save_theme_pack(&mut self, file_name: String, bytes: Vec<u8>, target: PackTarget) {
        match target {
            PackTarget::Library { replace } => {
                let Some(dir) = self.config_dir.as_deref() else {
                    return;
                };
                self.theme_packs
                    .save_to_library(dir, file_name, bytes, replace, false);
            }
            PackTarget::AddToLibrary { replace } => {
                let Some(dir) = self.config_dir.as_deref() else {
                    return;
                };
                self.theme_packs
                    .save_to_library(dir, file_name, bytes, replace, true);
            }
            PackTarget::File => {
                let Some(path) = self.pick_theme_pack_save_path(&file_name) else {
                    return;
                };
                self.theme_packs.save_to_file(path, bytes);
            }
        }
    }

    fn export_theme_pack(&mut self, key: &str) {
        let Some(from) = self.theme_pack_path(key) else {
            return;
        };
        let Some(to) = self.pick_theme_pack_save_path(key) else {
            return;
        };
        self.theme_packs.export_file(from, to);
    }

    /// Hand over what the reading, writing and scanning jobs finished, and keep watching
    /// the folder while "Manage theme packs" is open.
    pub(crate) fn poll_theme_packs(&mut self, ctx: &egui::Context) {
        let epoch = self.theme_pack_epoch();
        if let Some((read, from_file)) = self.theme_packs.opened(epoch) {
            self.editor.open_theme_pack(read, from_file);
        }
        while let Some(done) = self.theme_packs.written() {
            match done {
                theme_library::WriteResult::Saved(result, rescan) => {
                    self.editor.theme_pack_saved(result);
                    if rescan {
                        self.scan_theme_packs();
                    }
                }
                theme_library::WriteResult::AddedToLibrary(result) => {
                    self.editor.theme_pack_added(result);
                    self.scan_theme_packs();
                }
                theme_library::WriteResult::Exported(Ok(())) => {
                    self.editor
                        .set_status(coursecraft_ui_egui::tl!("Theme pack exported"));
                }
                theme_library::WriteResult::Exported(Err(e)) => {
                    self.editor.show_theme_pack_error(e);
                }
                theme_library::WriteResult::Renamed(result) => {
                    if let Err(e) = result {
                        self.editor.show_theme_pack_error(e);
                    }
                    self.scan_theme_packs();
                }
            }
        }
        if let Some(entries) = self.theme_packs.scanned() {
            self.editor.set_theme_pack_library(entries);
        }
        if self.editor.theme_pack_manager_open() {
            let now = ctx.input(|i| i.time);
            if self.theme_packs.due(now) {
                self.scan_theme_packs();
            }
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        if self.theme_packs.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
    }
}

/// Open the system file browser at `path`, without a shell.
// The Windows block returns early; the other platforms' block follows under `cfg`.
#[allow(clippy::needless_return)]
pub(crate) fn reveal_in_folder(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut command = std::process::Command::new("explorer");
        command.raw_arg(format!("/select,\"{}\"", path.display()));
        return command
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Couldn't open the folder: {e}"));
    }

    #[cfg(not(target_os = "windows"))]
    {
        #[cfg(target_os = "macos")]
        let mut command = {
            let mut command = std::process::Command::new("open");
            command.arg("-R").arg(path);
            command
        };

        #[cfg(not(target_os = "macos"))]
        let mut command = {
            let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
            let mut command = std::process::Command::new("xdg-open");
            command.arg(parent.unwrap_or_else(|| Path::new(".")));
            command
        };

        match command.status() {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(format!("Couldn't open the folder: {status}")),
            Err(e) => Err(format!("Couldn't open the folder: {e}")),
        }
    }
}

/// Whether `cli_with_player` should unpack the bundled player and append `--player <dir>`.
pub(crate) fn should_inject_bundled_player(args: &[String], has_player: bool) -> bool {
    if !has_player {
        return false;
    }
    if args
        .iter()
        .any(|a| a == "--player" || a.starts_with("--player=") || a == "--help" || a == "-h")
    {
        return false;
    }
    match args.get(1).map(String::as_str) {
        Some("publish") => true,
        Some("batch") => args
            .iter()
            .any(|a| a == "--publish" || a.starts_with("--publish=")),
        _ => false,
    }
}

/// Files the CLI's `publish` needs: put the embedded player in a temp folder and point at it.
fn cli_with_player(mut args: Vec<std::ffi::OsString>) -> std::process::ExitCode {
    let str_args: Vec<String> = args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    if !should_inject_bundled_player(&str_args, player_bundle::has_player()) {
        return coursecraft_cli::main_with_args(args);
    }
    let dir = std::env::temp_dir().join(format!("coursecraft-player-{}", std::process::id()));
    for file in player_bundle::player_files() {
        let path = dir.join(&file.path);
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, &file.bytes));
        if let Err(err) = written {
            eprintln!("error: {}: {err}", path.display());
            let _ = std::fs::remove_dir_all(&dir);
            return std::process::ExitCode::FAILURE;
        }
    }
    args.push("--player".into());
    args.push(dir.clone().into_os_string());
    let code = coursecraft_cli::main_with_args(args);
    let _ = std::fs::remove_dir_all(&dir);
    code
}

pub(crate) fn run_main() -> std::process::ExitCode {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    // The update helper: a copy started by an update to install it once the app has exited.
    if let Some(done) =
        craft_update::self_update::finish(&updates::UPDATE_APP, args.get(1..).unwrap_or_default())
    {
        return match done {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("CourseCraft update helper failed: {e}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    // `CourseCraft cli ...` and `CourseCraft mcp ...` run the agent tools with no window.
    let tool = args.get(1).and_then(|a| a.to_str()).map(str::to_owned);
    let tool_args = || {
        let name = format!("coursecraft {}", tool.as_deref().unwrap_or_default());
        std::iter::once(std::ffi::OsString::from(name))
            .chain(args.iter().skip(2).cloned())
            .collect::<Vec<_>>()
    };
    match tool.as_deref() {
        Some("cli") => return cli_with_player(tool_args()),
        Some("mcp") => return coursecraft_mcp::main_with_args(tool_args()),
        _ => {}
    }
    match run_editor_window() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// End this process after `wait`, when it has not ended by itself.
pub(crate) fn end_process_after(wait: std::time::Duration) {
    let _ = std::thread::Builder::new()
        .name("exit-limit".into())
        .spawn(move || {
            std::thread::sleep(wait);
            eprintln!("CourseCraft did not close in time and was ended");
            // On Windows `exit` waits for the libraries to unload, which a stuck driver can
            // block. Ending the process from outside does not wait.
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let ended = std::process::Command::new("taskkill")
                    .args(["/F", "/PID", &std::process::id().to_string()])
                    .creation_flags(0x0800_0000)
                    .status();
                if ended.is_ok_and(|status| status.success()) {
                    return;
                }
            }
            std::process::exit(0);
        });
}

pub(crate) fn editor_viewport_builder() -> egui::ViewportBuilder {
    #[cfg_attr(target_os = "macos", allow(unused_mut))]
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("CourseCraft")
        .with_inner_size(crate::desktop_window::DEFAULT_SIZE)
        .with_min_inner_size(crate::desktop_window::MIN_SIZE);
    // The window and taskbar icon on Windows and Linux. macOS takes the Dock icon from
    // the bundle's .icns, which has the system's padding; setting this would replace it.
    #[cfg(not(target_os = "macos"))]
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../icons/window-256.png")) {
        viewport = viewport.with_icon(icon);
    }
    viewport
}

pub(crate) fn parse_launch_args<I, S>(args: I) -> (bool, Option<PathBuf>)
where
    I: IntoIterator<Item = S>,
    S: Into<std::ffi::OsString>,
{
    let mut blank = false;
    let mut initial_path = None;
    let mut skip_value = false;
    for arg in args.into_iter().skip(1) {
        let os_arg: std::ffi::OsString = arg.into();
        if os_arg.is_empty() {
            continue;
        }
        let text = os_arg.to_string_lossy();
        // `--renderer gl`: the word after the flag is its value, not a file.
        if std::mem::take(&mut skip_value) {
            continue;
        }
        if text == "--renderer" {
            skip_value = true;
        } else if text == "--blank" {
            blank = true;
        } else if !text.starts_with("--") && initial_path.is_none() {
            initial_path = Some(PathBuf::from(os_arg));
        }
    }
    (blank, initial_path)
}

fn run_editor_window() -> eframe::Result {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let (blank, initial_path) = parse_launch_args(args.iter().cloned());

    let prefs::ConfigLocation {
        dir: config_dir,
        notice: config_notice,
    } = prefs::config_location();
    crash::install_panic_hook(config_dir.clone());

    let saved = config_dir
        .as_ref()
        .map(|d| prefs::load_prefs(d))
        .unwrap_or_default();
    let flag = crate::graphics::renderer_flag(args.iter().cloned());
    let env = std::env::var("COURSECRAFT_RENDERER").ok();
    let (renderer, renderer_notice) = coursecraft_ui_egui::renderer::resolve_renderer(
        flag.as_deref(),
        env.as_deref(),
        saved.renderer,
    );
    let mut notices: Vec<String> = config_notice.into_iter().chain(renderer_notice).collect();

    let mut result = launch_editor(
        renderer,
        saved.window,
        blank,
        &initial_path,
        &config_dir,
        &notices,
    );
    // A backend that cannot start must not leave the author without an editor: try
    // Automatic once, and say so in the status bar.
    if let Err(error) = &result
        && renderer != coursecraft_ui_egui::renderer::RendererPref::Automatic
    {
        eprintln!(
            "CourseCraft could not start with {}: {error}",
            renderer.label()
        );
        notices.push(format!(
            "{} could not start, so CourseCraft used the automatic renderer.",
            renderer.label()
        ));
        result = launch_editor(
            coursecraft_ui_egui::renderer::RendererPref::Automatic,
            saved.window,
            blank,
            &initial_path,
            &config_dir,
            &notices,
        );
    }
    result
}

fn launch_editor(
    renderer: coursecraft_ui_egui::renderer::RendererPref,
    saved_window: Option<prefs::WindowPrefs>,
    blank: bool,
    initial_path: &Option<PathBuf>,
    config_dir: &Option<PathBuf>,
    notices: &[String],
) -> eframe::Result {
    let (course, media) = initial_course_and_media(blank);
    crate::system_info::record_renderer(renderer.code());

    let viewport = crate::desktop_window::restore(editor_viewport_builder(), saved_window);
    let options = eframe::NativeOptions {
        viewport,
        wgpu_options: crate::graphics::wgpu_options_for(renderer),
        ..Default::default()
    };
    let initial_path = initial_path.clone();
    let config_dir = config_dir.clone();
    let notices = notices.to_vec();
    eframe::run_native(
        "CourseCraft",
        options,
        Box::new(move |cc| {
            crate::desktop_window::place(cc, saved_window);
            if let Some(state) = &cc.wgpu_render_state {
                crate::system_info::record_gpu(&state.adapter.get_info());
            }
            coursecraft_ui_egui::install_fonts(&cc.egui_ctx);
            let mut app = EditorApp::new_desktop(course, config_dir);
            app.editor.set_project_media(media);
            let mode = app.prefs.theme.resolve(&cc.egui_ctx);
            coursecraft_ui_egui::coursecraft_render::apply_style(&cc.egui_ctx, mode);
            if let Ok(mut slot) = app.repaint_ctx.lock() {
                *slot = Some(cc.egui_ctx.clone());
            }
            app.probe_screenshots(crate::screenshot::probe);
            app.startup(initial_path, blank);
            if !notices.is_empty() {
                app.editor.set_status(notices.join(" "));
            }
            Ok(Box::new(app))
        }),
    )
}

fn state_pictures_at_cap_status(skipped: usize, max_states: usize) -> String {
    let max_str = max_states.to_string();
    if skipped == 1 {
        coursecraft_ui_egui::i18n::translate_with(
            "This object already has the maximum of {max} states. Skipped 1 file.",
            &[("max", &max_str)],
        )
    } else {
        let skipped_str = skipped.to_string();
        coursecraft_ui_egui::i18n::translate_with(
            "This object already has the maximum of {max} states. Skipped {skipped} files.",
            &[("max", &max_str), ("skipped", &skipped_str)],
        )
    }
}

fn state_pictures_status(
    added: usize,
    skipped: usize,
    last_read_error: Option<(&str, &str)>,
    max_states: usize,
) -> Option<String> {
    if skipped == 0 {
        return (added == 0)
            .then_some(last_read_error)
            .flatten()
            .map(|(name, error)| {
                coursecraft_ui_egui::i18n::translate_with(
                    "Couldn't read {name}: {error}",
                    &[("name", name), ("error", error)],
                )
            });
    }

    let max_str = max_states.to_string();
    let skipped_str = skipped.to_string();
    if added > 0 {
        let added_str = added.to_string();
        return Some(match (added, skipped) {
            (1, 1) => coursecraft_ui_egui::i18n::translate_with(
                "Added 1 state from picture. Skipped 1 file (reached the {max} state limit).",
                &[("max", &max_str)],
            ),
            (1, _) => coursecraft_ui_egui::i18n::translate_with(
                "Added 1 state from picture. Skipped {skipped} files (reached the {max} state limit).",
                &[("skipped", &skipped_str), ("max", &max_str)],
            ),
            (_, 1) => coursecraft_ui_egui::i18n::translate_with(
                "Added {n} states from pictures. Skipped 1 file (reached the {max} state limit).",
                &[("n", &added_str), ("max", &max_str)],
            ),
            (_, _) => coursecraft_ui_egui::i18n::translate_with(
                "Added {n} states from pictures. Skipped {skipped} files (reached the {max} state limit).",
                &[
                    ("n", &added_str),
                    ("skipped", &skipped_str),
                    ("max", &max_str),
                ],
            ),
        });
    }

    if let Some((name, error)) = last_read_error {
        return Some(if skipped == 1 {
            coursecraft_ui_egui::i18n::translate_with(
                "Couldn't read {name}: {error}. Skipped 1 file (reached the {max} state limit).",
                &[("name", name), ("error", error), ("max", &max_str)],
            )
        } else {
            coursecraft_ui_egui::i18n::translate_with(
                "Couldn't read {name}: {error}. Skipped {skipped} files (reached the {max} state limit).",
                &[
                    ("name", name),
                    ("error", error),
                    ("skipped", &skipped_str),
                    ("max", &max_str),
                ],
            )
        });
    }

    Some(if skipped == 1 {
        coursecraft_ui_egui::i18n::translate_with(
            "Skipped 1 file (reached the {max} state limit).",
            &[("max", &max_str)],
        )
    } else {
        coursecraft_ui_egui::i18n::translate_with(
            "Skipped {skipped} files (reached the {max} state limit).",
            &[("skipped", &skipped_str), ("max", &max_str)],
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TINY_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    fn app_with_photo_states(state_count: usize) -> (EditorApp, String) {
        let states: Vec<_> = (1..=state_count)
            .map(|i| serde_json::json!({ "name": format!("custom{i}") }))
            .collect();
        let mut app = EditorApp::new_desktop(crate::initial_course(true), None);
        let slide = app.editor.selection.slide.clone();
        app.editor
            .run(
                "object.add",
                serde_json::json!({
                    "slide": slide,
                    "id": "photo",
                    "frame": { "x": 0, "y": 0, "w": 100, "h": 100 },
                    "kind": { "type": "image", "src": "media/base.png", "alt": "Base" },
                    "states": states
                }),
            )
            .expect("add picture");
        (app, slide)
    }

    #[test]
    fn states_regression_picture_reads_limited_to_free_slots() {
        let (mut app, slide) = app_with_photo_states(coursecraft_course::MAX_STATES_PER_OBJECT - 1);
        let paths = vec!["first.png".into(), "second.png".into(), "third.png".into()];
        let mut reads = Vec::new();
        app.load_state_pictures(&slide, "photo", paths, |path| {
            reads.push(path.to_owned());
            Err(std::io::ErrorKind::NotFound.into())
        });
        assert_eq!(reads, [PathBuf::from("first.png")]);
        let status = &app.editor.ui.status_message.as_ref().unwrap().0;
        assert!(status.contains("Couldn't read first.png"));
        assert!(status.contains("Skipped 2"));
    }

    #[test]
    fn states_regression_picture_reads_adds_up_to_cap_and_reports_skipped() {
        let (mut app, slide) = app_with_photo_states(coursecraft_course::MAX_STATES_PER_OBJECT - 2);
        let paths = vec![
            "first.png".into(),
            "second.png".into(),
            "third.png".into(),
            "fourth.png".into(),
            "fifth.png".into(),
        ];
        let mut reads = Vec::new();
        app.load_state_pictures(&slide, "photo", paths, |path| {
            reads.push(path.to_owned());
            Ok(TINY_PNG.to_vec())
        });
        assert_eq!(
            reads,
            [PathBuf::from("first.png"), PathBuf::from("second.png")]
        );
        let (obj, _) = app
            .editor
            .session
            .course
            .slide(&slide)
            .and_then(|s| s.object("photo"))
            .expect("photo exists");
        assert_eq!(obj.states.len(), coursecraft_course::MAX_STATES_PER_OBJECT);
        let status = &app.editor.ui.status_message.as_ref().unwrap().0;
        assert!(status.contains("Added 2"), "status was: {status}");
        assert!(status.contains("Skipped 3"), "status was: {status}");
    }

    #[test]
    fn states_regression_picture_reads_zero_at_cap() {
        let (mut app, slide) = app_with_photo_states(coursecraft_course::MAX_STATES_PER_OBJECT);
        let paths = vec!["first.png".into(), "second.png".into(), "third.png".into()];
        let mut reads = Vec::new();
        app.load_state_pictures(&slide, "photo", paths, |path| {
            reads.push(path.to_owned());
            Ok(TINY_PNG.to_vec())
        });
        assert!(reads.is_empty());
        let status = &app.editor.ui.status_message.as_ref().unwrap().0;
        assert!(status.contains("32"), "status was: {status}");
        assert!(status.contains("Skipped 3"), "status was: {status}");
    }

    #[test]
    fn states_regression_picture_read_error_without_skip_keeps_message() {
        let (mut app, slide) = app_with_photo_states(0);
        let paths = vec!["first.png".into()];
        let mut reads = Vec::new();
        app.load_state_pictures(&slide, "photo", paths, |path| {
            reads.push(path.to_owned());
            Err(std::io::ErrorKind::NotFound.into())
        });
        assert_eq!(reads, [PathBuf::from("first.png")]);
        let status = &app.editor.ui.status_message.as_ref().unwrap().0;
        assert!(
            status.contains("Couldn't read first.png"),
            "status was: {status}"
        );
        assert!(!status.contains("Skipped"), "status was: {status}");
    }

    fn install_fake_transcribe_model(
        models_root: &Path,
        spec: &coursecraft_transcribe::registry::ModelSpec,
    ) {
        let paths = coursecraft_transcribe::download::ModelPaths::for_spec(models_root, spec);
        std::fs::create_dir_all(&paths.install).expect("create model install dir");
        for file in spec.files {
            let dest = paths.install.join(file.path);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).expect("create model file parent");
            }
            let handle = std::fs::File::create(&dest).expect("create model file");
            handle.set_len(file.size).expect("set model file len");
        }
        std::fs::write(
            paths.install.join(coursecraft_transcribe::download::MARKER),
            serde_json::json!({ "revision": spec.revision }).to_string(),
        )
        .expect("write model install marker");
    }

    #[test]
    fn m101_t6b_new_desktop_loads_installed_transcribe_models_on_startup() {
        let config_dir = std::env::temp_dir().join(format!(
            "coursecraft-m101-t6b-startup-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&config_dir);
        let models_root = config_dir.join(crate::transcribe_runtime::MODELS_FOLDER);
        let tiny = coursecraft_transcribe::registry::model_spec(
            coursecraft_transcribe::registry::ModelId::WhisperTinyEn,
        )
        .expect("tiny spec");
        let aligner = coursecraft_transcribe::registry::model_spec(
            coursecraft_transcribe::registry::ModelId::Wav2vec2Base960h,
        )
        .expect("aligner spec");
        install_fake_transcribe_model(&models_root, tiny);
        install_fake_transcribe_model(&models_root, aligner);

        let saved_prefs = prefs::Prefs {
            default_transcribe_model: "whisper-tiny-en".to_string(),
            ..prefs::Prefs::default()
        };
        prefs::save_prefs(&config_dir, &saved_prefs).expect("save prefs");

        let app = EditorApp::new_desktop(crate::initial_course(true), Some(config_dir.clone()));
        assert!(app.editor.transcription.checked);
        let installed =
            coursecraft_ui_egui::transcription::installed_transcribers(&app.editor.transcription);
        assert!(installed.iter().any(|m| m.id == "whisper-tiny-en"));
        assert_eq!(app.editor.transcription.default_model, "whisper-tiny-en");

        // When no default is saved, startup picks the first runnable installed model.
        prefs::save_prefs(&config_dir, &prefs::Prefs::default()).expect("save empty default prefs");
        let app_default =
            EditorApp::new_desktop(crate::initial_course(true), Some(config_dir.clone()));
        assert!(app_default.editor.transcription.checked);
        assert_eq!(
            app_default.editor.transcription.default_model,
            "whisper-tiny-en"
        );

        let _ = std::fs::remove_dir_all(&config_dir);
    }
}
