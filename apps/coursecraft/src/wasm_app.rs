//! Web (wasm32) entry point, browser guards, and web-only `EditorApp` methods.
//! Offline transcription is desktop only: the transcribe requests are
//! accepted and ignored by the web request match in `main.rs`, so this
//! build never links the transcription crate.

#[cfg(target_arch = "wasm32")]
use coursecraft_course::Course;
#[cfg(target_arch = "wasm32")]
use coursecraft_engine::Session;
#[cfg(target_arch = "wasm32")]
use coursecraft_ui_egui::Editor;

#[cfg(target_arch = "wasm32")]
use crate::{
    EditorApp, ai, initial_course_and_media, into_arc_media, player_bundle, publish, web_state,
};

#[cfg(target_arch = "wasm32")]
#[allow(clippy::large_enum_variant)]
pub(crate) enum WebPublishJob {
    Preparing {
        standard: coursecraft_ui_egui::PublishStandard,
        scope: coursecraft_course::PublishScope,
    },
    Zipping {
        standard: coursecraft_ui_egui::PublishStandard,
        zipper: coursecraft_publish::PackageZipper,
    },
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn resolve_web_theme(
    ctx: &egui::Context,
) -> coursecraft_ui_egui::coursecraft_render::ThemeMode {
    coursecraft_ui_egui::coursecraft_render::ThemePref::System.resolve(ctx)
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn should_prevent_browser_file_shortcut(
    ctrl_or_meta: bool,
    alt: bool,
    shift: bool,
    key: &str,
) -> bool {
    if !ctrl_or_meta {
        return false;
    }
    if alt {
        return !shift && key.eq_ignore_ascii_case("n");
    }
    match key.to_ascii_lowercase().as_str() {
        "s" => true,
        "o" | "n" => !shift,
        _ => false,
    }
}

#[cfg(target_arch = "wasm32")]
const WEB_SAVE_NOTICE_STORAGE_KEY: &str = "coursecraft:web_save_notice_seen";
#[cfg(target_arch = "wasm32")]
const WEB_PREVIEW_DEVICE_STORAGE_KEY: &str = "coursecraft:preview_device";
#[cfg(target_arch = "wasm32")]
const OFF_SLIDE_STORAGE_KEY: &str = "coursecraft:show_off_slide_objects";
#[cfg(target_arch = "wasm32")]
const WEB_LANGUAGE_STORAGE_KEY: &str = "coursecraft:language";

#[cfg(target_arch = "wasm32")]
pub(crate) fn web_language() -> Option<String> {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(WEB_LANGUAGE_STORAGE_KEY).ok().flatten())
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn persist_web_language(setting: &str) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(WEB_LANGUAGE_STORAGE_KEY, setting);
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn persist_show_off_slide_objects(show: bool) {
    if let Some(storage) =
        web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    {
        let _ = storage.set_item(OFF_SLIDE_STORAGE_KEY, if show { "true" } else { "false" });
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn web_save_notice_seen() -> bool {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(WEB_SAVE_NOTICE_STORAGE_KEY).ok().flatten())
        .is_some_and(|v| v == "1")
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn persist_web_save_notice_seen() {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(WEB_SAVE_NOTICE_STORAGE_KEY, "1");
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn web_preview_device() -> coursecraft_ui_egui::PreviewDevice {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(WEB_PREVIEW_DEVICE_STORAGE_KEY).ok().flatten())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn persist_web_preview_device(device: coursecraft_ui_egui::PreviewDevice) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten())
        && let Ok(raw) = serde_json::to_string(&device)
    {
        let _ = storage.set_item(WEB_PREVIEW_DEVICE_STORAGE_KEY, &raw);
    }
}

#[cfg(target_arch = "wasm32")]
fn install_web_file_shortcut_guard(window: &web_sys::Window) {
    use eframe::wasm_bindgen::{JsCast as _, closure::Closure};

    let listener = Closure::<dyn FnMut(web_sys::Event)>::new(|event: web_sys::Event| {
        if let Ok(kb) = event.dyn_into::<web_sys::KeyboardEvent>() {
            let alt = kb.alt_key();
            if alt
                && let Some(target) = kb.target()
                && let Ok(el) = target.dyn_into::<web_sys::Element>()
            {
                let tag = el.tag_name();
                if tag.eq_ignore_ascii_case("INPUT") || tag.eq_ignore_ascii_case("TEXTAREA") {
                    return;
                }
            }
            if should_prevent_browser_file_shortcut(
                kb.ctrl_key() || kb.meta_key(),
                alt,
                kb.shift_key(),
                &kb.key(),
            ) {
                kb.prevent_default();
            }
        }
    });
    let target: &web_sys::EventTarget = window.as_ref();
    let _ = target.add_event_listener_with_callback("keydown", listener.as_ref().unchecked_ref());
    listener.forget();
}

#[cfg(target_arch = "wasm32")]
fn install_web_beforeunload_guard(
    window: &web_sys::Window,
    dirty: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    use eframe::wasm_bindgen::{JsCast as _, JsValue, closure::Closure};

    let listener = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        if dirty.load(std::sync::atomic::Ordering::Relaxed) {
            event.prevent_default();
            let _ = js_sys::Reflect::set(
                event.as_ref(),
                &JsValue::from_str("returnValue"),
                &JsValue::from_str(""),
            );
        }
    });
    let target: &web_sys::EventTarget = window.as_ref();
    let _ =
        target.add_event_listener_with_callback("beforeunload", listener.as_ref().unchecked_ref());
    listener.forget();
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn fetch_ui_fallback_font(ctx: egui::Context) {
    static FETCH_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if coursecraft_ui_egui::coursecraft_render::ui_fallback_font_installed(&ctx)
        || FETCH_STARTED.swap(true, std::sync::atomic::Ordering::Relaxed)
    {
        return;
    }
    let request = ehttp::Request::get("./GoogleSans.ttf");
    ehttp::fetch(request, move |result| {
        if let Ok(response) = result
            && response.ok
        {
            let installed = coursecraft_ui_egui::coursecraft_render::install_ui_fallback_font(
                &ctx,
                std::sync::Arc::from(response.bytes),
            );
            if !installed {
                FETCH_STARTED.store(false, std::sync::atomic::Ordering::Relaxed);
            }
        } else {
            FETCH_STARTED.store(false, std::sync::atomic::Ordering::Relaxed);
        }
    });
}

/// Outcome of fetching a single locale catalog file on demand in the web editor.
#[cfg(any(target_arch = "wasm32", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WebCatalogOutcome {
    Loaded {
        setting: String,
        code: String,
        tsv: String,
    },
    Failed {
        code: String,
        previous: String,
    },
}

/// True when `tsv` contains at least one valid non-comment 3-column catalog row.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn catalog_tsv_has_rows(tsv: &str) -> bool {
    let text = tsv.strip_prefix('\u{feff}').unwrap_or(tsv);
    text.lines().any(|raw| {
        let line = raw.trim_end_matches('\r');
        if line.is_empty() || line.starts_with('#') {
            return false;
        }
        let mut cols = line.splitn(3, '\t');
        matches!(
            (cols.next(), cols.next(), cols.next()),
            (Some(_), Some(src), Some(tr)) if !src.is_empty() && !tr.is_empty() && !tr.contains('\t')
        )
    })
}

/// Apply the result of a web locale catalog fetch.
///
/// On failure, the editor stays in `previous`, reports the problem in English,
/// and never calls `save` so an unloaded language is never persisted.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn apply_web_catalog_outcome(
    editor: &mut coursecraft_ui_egui::Editor,
    outcome: WebCatalogOutcome,
    install: impl FnOnce(&str, &str),
    save: impl FnOnce(&str),
) {
    match outcome {
        WebCatalogOutcome::Loaded { setting, code, tsv } => {
            if !catalog_tsv_has_rows(&tsv) {
                editor.set_status(format!(
                    "Could not load the \"{code}\" language file. Staying in the previous language."
                ));
                return;
            }
            install(&code, &tsv);
            editor.set_language(&setting);
            save(&editor.language);
        }
        WebCatalogOutcome::Failed { code, previous } => {
            if !previous.is_empty() {
                editor.set_language(&previous);
            }
            editor.set_status(format!(
                "Could not load the \"{code}\" language file. Staying in the previous language."
            ));
        }
    }
}

/// Fetch a single locale's translation catalog on demand in the web editor, so
/// the wasm download never embeds all 26 full catalogs (> 1.5 MB compressed).
#[cfg(target_arch = "wasm32")]
pub(crate) fn fetch_ui_catalog(
    ctx: egui::Context,
    setting: String,
    code: String,
    previous: String,
    tx: std::sync::mpsc::Sender<WebCatalogOutcome>,
) {
    let code = code.trim().to_ascii_lowercase();
    if code.is_empty()
        || code == "en"
        || code == "pseudo"
        || coursecraft_ui_egui::i18n::is_catalog_loaded(&code)
    {
        return;
    }
    // Load the fallback font whenever a non-Latin interface language is requested.
    if !matches!(
        code.as_str(),
        "de" | "es" | "fr" | "id" | "it" | "nl" | "pl" | "pt-br" | "tr"
    ) {
        fetch_ui_fallback_font(ctx.clone());
    }
    let url = format!("./locales/{code}/coursecraft.tsv");
    let request = ehttp::Request::get(&url);
    ehttp::fetch(request, move |result| {
        let outcome = match result {
            Ok(response) if response.ok => match std::str::from_utf8(&response.bytes) {
                Ok(text) if catalog_tsv_has_rows(text) => WebCatalogOutcome::Loaded {
                    setting,
                    code,
                    tsv: text.to_owned(),
                },
                _ => WebCatalogOutcome::Failed { code, previous },
            },
            _ => WebCatalogOutcome::Failed { code, previous },
        };
        let _ = tx.send(outcome);
        ctx.request_repaint();
    });
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn run_main() {
    use eframe::wasm_bindgen::JsCast as _;

    wasm_bindgen_futures::spawn_local(async {
        let window = web_sys::window();
        let web_dirty = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        if let Some(ref w) = window {
            install_web_file_shortcut_guard(w);
            install_web_beforeunload_guard(w, std::sync::Arc::clone(&web_dirty));
        }
        let blank = window
            .as_ref()
            .and_then(|w| w.location().search().ok())
            .is_some_and(|q| q.contains("blank"));
        let canvas = window
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("coursecraft_canvas"))
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok());
        let Some(canvas) = canvas else {
            web_sys::console::error_1(&"coursecraft: canvas #coursecraft_canvas not found".into());
            return;
        };

        let (course, media) = initial_course_and_media(blank);
        let mut editor = Editor::new(course);
        editor.set_theme_pref(coursecraft_ui_egui::coursecraft_render::ThemePref::System);
        let low_memory = web_sys::window().is_some_and(|window| {
            js_sys::Reflect::get(
                window.as_ref(),
                &eframe::wasm_bindgen::JsValue::from_str("navigator"),
            )
            .ok()
            .filter(|nav| !nav.is_null() && !nav.is_undefined())
            .and_then(|nav| {
                js_sys::Reflect::get(
                    &nav,
                    &eframe::wasm_bindgen::JsValue::from_str("deviceMemory"),
                )
                .ok()
            })
            .and_then(|v| v.as_f64())
            .is_some_and(|gb| gb.is_finite() && gb > 0.0 && gb <= 4.0)
        });
        editor.set_low_memory_device(low_memory);
        editor.set_media(media);
        editor.set_publish_available(player_bundle::has_player());
        // Pack files can be opened and downloaded; there is no library folder.
        editor.set_theme_pack_support(false);
        editor.set_preview_device(web_preview_device());
        editor.ui.prefs.show_off_slide_objects = web_sys::window()
            .and_then(|window| window.local_storage().ok().flatten())
            .and_then(|storage| storage.get_item(OFF_SLIDE_STORAGE_KEY).ok().flatten())
            .as_deref()
            != Some("false");
        editor.set_coach_marks_done(false);
        if !blank {
            editor.ui.show_welcome = true;
            editor.ui.has_loaded_course = false;
        }

        let (import_tx, import_rx) = std::sync::mpsc::channel();
        let (background_audio_tx, background_audio_rx) = std::sync::mpsc::channel();
        let (document_tx, document_rx) = std::sync::mpsc::channel();
        let (player_preset_tx, player_preset_rx) = std::sync::mpsc::channel();
        let (project_open_tx, project_open_rx) = std::sync::mpsc::channel();
        let (theme_pack_open_tx, theme_pack_open_rx) = std::sync::mpsc::channel();
        let (pptx_import_tx, pptx_import_rx) = std::sync::mpsc::channel();
        let (scorm_import_tx, scorm_import_rx) = std::sync::mpsc::channel();
        let (catalog_tx, catalog_rx) = std::sync::mpsc::channel();
        let mut web_unsaved = web_state::WebUnsavedState::new(editor.session.revision);
        if web_save_notice_seen() {
            web_unsaved.dismiss_download_notice();
        }
        if let Err(e) = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(move |cc| {
                    coursecraft_ui_egui::install_fonts(&cc.egui_ctx);
                    let previous_lang = editor.language.clone();
                    if let Some(saved_lang) = web_language() {
                        let start_lang = coursecraft_ui_egui::i18n::resolve(&saved_lang);
                        let start_code =
                            coursecraft_ui_egui::i18n::I18N.code(start_lang).to_owned();
                        if coursecraft_ui_egui::i18n::is_catalog_loaded(&start_code) {
                            editor.set_language(&saved_lang);
                        } else {
                            fetch_ui_catalog(
                                cc.egui_ctx.clone(),
                                saved_lang,
                                start_code,
                                previous_lang,
                                catalog_tx.clone(),
                            );
                        }
                    } else {
                        let start_lang = coursecraft_ui_egui::i18n::resolve(&editor.language);
                        let start_code =
                            coursecraft_ui_egui::i18n::I18N.code(start_lang).to_owned();
                        if !coursecraft_ui_egui::i18n::is_catalog_loaded(&start_code) {
                            fetch_ui_catalog(
                                cc.egui_ctx.clone(),
                                editor.language.clone(),
                                start_code,
                                previous_lang,
                                catalog_tx.clone(),
                            );
                        }
                    }
                    coursecraft_ui_egui::coursecraft_render::apply_style(
                        &cc.egui_ctx,
                        resolve_web_theme(&cc.egui_ctx),
                    );
                    Ok(Box::new(EditorApp {
                        editor,
                        ai: ai::AiClient::new(),
                        ai_course_epoch: None,
                        import_tx,
                        import_rx,
                        background_audio_tx,
                        background_audio_rx,
                        document_tx,
                        document_rx,
                        player_preset_tx,
                        player_preset_rx,
                        project_open_tx,
                        project_open_rx,
                        theme_pack_open_tx,
                        theme_pack_open_rx,
                        pptx_import_tx,
                        pptx_import_rx,
                        scorm_import_tx,
                        scorm_import_rx,
                        catalog_tx,
                        catalog_rx,
                        web_unsaved,
                        web_dirty,
                        web_publish: None,
                    }))
                }),
            )
            .await
        {
            web_sys::console::error_1(&e);
        }
    });
}

/// The web editor zips in chunks on the UI thread and reports bytes, not files: the same bar as
/// the desktop, in its "Writing package" step.
#[cfg(target_arch = "wasm32")]
fn web_progress(fraction: f32) -> coursecraft_ui_egui::PublishProgressInfo {
    coursecraft_ui_egui::PublishProgressInfo {
        fraction,
        step: coursecraft_ui_egui::PublishStep::Writing,
        done_files: 0,
        total_files: 0,
        current: None,
    }
}

#[cfg(target_arch = "wasm32")]
impl EditorApp {
    pub(crate) fn step_web_publish(&mut self, ctx: &egui::Context) {
        const CHUNK_BYTES: usize = 256 * 1024;
        let Some(job) = self.web_publish.take() else {
            return;
        };
        // Cancel drops the job between chunks: nothing is downloaded.
        if self.editor.publish_cancel_requested() {
            self.editor.set_publish_cancelled();
            return;
        }
        match job {
            WebPublishJob::Preparing { standard, scope } => {
                let course = match self.editor.session.course.scoped_for_publish(&scope) {
                    Ok(course) => course,
                    Err(err) => {
                        self.editor.set_publish_failure(err);
                        return;
                    }
                };
                let pkg_standard = publish::package_standard(standard);
                let player = player_bundle::player_files();
                match publish::package_files_from(
                    &course,
                    &self.editor.media,
                    pkg_standard,
                    &player,
                ) {
                    Ok(files) => {
                        self.editor.set_publish_progress_info(web_progress(0.0));
                        self.web_publish = Some(WebPublishJob::Zipping {
                            standard,
                            zipper: coursecraft_publish::PackageZipper::new(files),
                        });
                        ctx.request_repaint();
                    }
                    Err(err) => {
                        self.editor.set_publish_failure(err);
                    }
                }
            }
            WebPublishJob::Zipping {
                standard,
                mut zipper,
            } => match zipper.step(CHUNK_BYTES) {
                Ok(coursecraft_publish::ZipStep::InProgress {
                    bytes_done,
                    bytes_total,
                }) => {
                    let progress = if bytes_total == 0 {
                        1.0
                    } else {
                        bytes_done as f32 / bytes_total as f32
                    };
                    self.editor
                        .set_publish_progress_info(web_progress(progress));
                    self.web_publish = Some(WebPublishJob::Zipping { standard, zipper });
                    ctx.request_repaint();
                }
                Ok(coursecraft_publish::ZipStep::Done(bytes)) => {
                    let stem = sanitize_filename_stem(&self.editor.session.course.title, "course");
                    let file_name = format!("{stem}-{}.zip", standard.file_stem());
                    match web_download_bytes(&file_name, &bytes, "application/zip") {
                        Ok(()) => self
                            .editor
                            .set_publish_success(file_name, bytes.len() as u64),
                        Err(err) => self
                            .editor
                            .set_publish_failure(format!("Couldn't download {file_name}: {err}")),
                    }
                }
                Err(err) => {
                    self.editor
                        .set_publish_failure(format!("Couldn't create the zip file: {err}"));
                }
            },
        }
    }

    pub(crate) fn guard_web_unsaved(
        &mut self,
        action: web_state::WebPendingAction,
        ctx: &egui::Context,
    ) {
        let rev = self.editor.session.revision;
        if let Some(ready) = self.web_unsaved.request_or_run(action, rev) {
            self.execute_web_pending_action(ready, ctx);
        }
    }

    pub(crate) fn execute_web_pending_action(
        &mut self,
        action: web_state::WebPendingAction,
        ctx: &egui::Context,
    ) {
        match action {
            web_state::WebPendingAction::New => {
                let course = Session::new_course("Untitled course").course;
                self.editor.replace_course(course);
                self.web_unsaved.reset_for_new(self.editor.session.revision);
            }
            web_state::WebPendingAction::Open => {
                let tx = self.project_open_tx.clone();
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let file = rfd::AsyncFileDialog::new()
                        .add_filter(
                            coursecraft_ui_egui::tl!("CourseCraft Project (*.ccraft, *.json)"),
                            &["ccraft", "json", "cctheme"],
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
            web_state::WebPendingAction::OpenExample(id) => {
                self.editor.open_example(id);
                self.web_unsaved.reset_for_new(self.editor.session.revision);
            }
            web_state::WebPendingAction::OpenTemplate(id) => {
                self.editor.open_template(id);
                self.web_unsaved.reset_for_new(self.editor.session.revision);
            }
            web_state::WebPendingAction::ImportPptx => {
                let tx = self.pptx_import_tx.clone();
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let file = rfd::AsyncFileDialog::new()
                        .add_filter(coursecraft_ui_egui::tl!("PowerPoint (*.pptx)"), &["pptx"])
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
            web_state::WebPendingAction::ImportScorm => {
                let tx = self.scorm_import_tx.clone();
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let file = rfd::AsyncFileDialog::new()
                        .add_filter(coursecraft_ui_egui::tl!("SCORM package (*.zip)"), &["zip"])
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
            web_state::WebPendingAction::OpenDroppedProject => {
                if let Some((name, bytes)) = self.web_unsaved.take_pending_drop() {
                    self.open_web_project_bytes(&name, &bytes);
                }
            }
            web_state::WebPendingAction::ImportDroppedScorm => {
                if let Some((name, bytes)) = self.web_unsaved.take_pending_drop() {
                    let title = std::path::Path::new(&name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Imported course")
                        .to_owned();
                    self.finish_import_scorm(&bytes, &title);
                }
            }
            web_state::WebPendingAction::ImportDroppedPptx => {
                if let Some((name, bytes)) = self.web_unsaved.take_pending_drop() {
                    let title = std::path::Path::new(&name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Imported course")
                        .to_owned();
                    self.finish_import_pptx(&bytes, &title);
                }
            }
        }
    }

    pub(crate) fn perform_web_save(&mut self) -> bool {
        let media = self.editor.used_media();
        match coursecraft_format::save_project(&self.editor.session.course, &media) {
            Ok(bytes) => {
                let stem = sanitize_filename_stem(&self.editor.session.course.title, "Untitled");
                let file_name = format!("{stem}.ccraft");
                match web_download_bytes(&file_name, &bytes, "application/octet-stream") {
                    Ok(()) => {
                        self.web_unsaved
                            .mark_saved_as(self.editor.session.revision, file_name.clone());
                        self.web_unsaved.record_download_save();
                        self.editor
                            .set_status(coursecraft_ui_egui::i18n::translate_with(
                                "Downloaded {file_name}",
                                &[("file_name", &coursecraft_ui_egui::i18n::ltr(&file_name))],
                            ));
                        true
                    }
                    Err(err) => {
                        self.editor
                            .set_status(coursecraft_ui_egui::i18n::translate_with(
                                "Couldn't download {file_name}: {err}",
                                &[
                                    ("file_name", &coursecraft_ui_egui::i18n::ltr(&file_name)),
                                    ("err", &err),
                                ],
                            ));
                        false
                    }
                }
            }
            Err(err) => {
                self.editor
                    .set_status(coursecraft_ui_egui::i18n::translate_with(
                        "Couldn't save project: {err}",
                        &[("err", &err.to_string())],
                    ));
                false
            }
        }
    }

    pub(crate) fn open_web_project_bytes(&mut self, name: &str, bytes: &[u8]) {
        // A theme pack holds a look and no course: show it, leave the course alone.
        if web_state::is_theme_pack_upload(name, bytes) {
            web_state::open_web_theme_pack_bytes(&mut self.editor, bytes);
            return;
        }
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".ccraft") {
            match coursecraft_format::open_project(bytes) {
                Ok(project) => {
                    self.editor.replace_course(project.course);
                    self.editor.set_media(into_arc_media(project.media));
                    self.web_unsaved
                        .mark_saved_as(self.editor.session.revision, name.to_owned());
                    self.editor
                        .set_status(coursecraft_ui_egui::i18n::translate_with(
                            "Opened {name}",
                            &[("name", &coursecraft_ui_egui::i18n::ltr(name))],
                        ));
                }
                Err(err) => {
                    self.editor
                        .set_status(coursecraft_ui_egui::i18n::translate_with(
                            "Couldn't open {name}: {err}",
                            &[
                                ("name", &coursecraft_ui_egui::i18n::ltr(name)),
                                ("err", &err.to_string()),
                            ],
                        ));
                }
            }
        } else if lower.ends_with(".json") {
            match std::str::from_utf8(bytes)
                .map_err(|e| e.to_string())
                .and_then(|text| Course::from_json(text).map_err(|e| e.to_string()))
            {
                Ok(course) => {
                    self.editor.replace_course(course);
                    self.editor.set_media(Vec::new());
                    self.web_unsaved
                        .mark_saved_as(self.editor.session.revision, name.to_owned());
                    self.editor
                        .set_status(coursecraft_ui_egui::i18n::translate_with(
                            "Opened {name}",
                            &[("name", &coursecraft_ui_egui::i18n::ltr(name))],
                        ));
                }
                Err(err) => {
                    self.editor
                        .set_status(coursecraft_ui_egui::i18n::translate_with(
                            "Couldn't open {name}: {err}",
                            &[
                                ("name", &coursecraft_ui_egui::i18n::ltr(name)),
                                ("err", &err.to_string()),
                            ],
                        ));
                }
            }
        } else {
            self.editor.set_status(coursecraft_ui_egui::tl!(
                "Choose a .ccraft or course.json file to open."
            ));
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn sanitize_filename_stem(title: &str, fallback: &str) -> String {
    let sanitized = title
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
        .trim()
        .to_string();
    if sanitized.is_empty() {
        fallback.to_string()
    } else {
        sanitized
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn web_download_bytes(file_name: &str, bytes: &[u8], mime: &str) -> Result<(), String> {
    use eframe::wasm_bindgen::JsCast as _;

    let window = web_sys::window().ok_or_else(|| "no browser window".to_string())?;
    let document = window
        .document()
        .ok_or_else(|| "no browser document".to_string())?;
    let body = document
        .body()
        .ok_or_else(|| "no document body".to_string())?;

    let array = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::of1(&array.into());
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(mime);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)
        .map_err(|e| format!("Blob failed: {e:?}"))?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)
        .map_err(|e| format!("Object URL failed: {e:?}"))?;

    let anchor_el = document
        .create_element("a")
        .map_err(|e| format!("create_element failed: {e:?}"))?;
    let anchor = anchor_el
        .dyn_into::<web_sys::HtmlAnchorElement>()
        .map_err(|_| "created element is not an anchor".to_string())?;
    anchor.set_href(&url);
    anchor.set_download(file_name);
    let _ = anchor.style().set_property("display", "none");
    let _ = body.append_child(&anchor);
    anchor.click();
    let _ = body.remove_child(&anchor);
    let _ = web_sys::Url::revoke_object_url(&url);
    Ok(())
}

#[cfg(test)]
mod m111_s6_tests {
    use super::*;

    fn extract_relative_fetch_roots(source: &str) -> Vec<String> {
        let mut roots = Vec::new();
        // Match string literals starting with "./" inside Request::get(...) or format!("./...")
        // used to build fetch URLs in wasm_app.rs.
        let mut from = 0;
        while let Some(off) = source.get(from..).and_then(|s| s.find("\"./")) {
            let start = from + off + 3;
            let Some(end_off) = source.get(start..).and_then(|s| s.find('"')) else {
                break;
            };
            let rel = &source[start..start + end_off];
            from = start + end_off + 1;
            let top = rel.split('/').next().unwrap_or_default();
            if !top.is_empty() && !top.contains('{') && !roots.iter().any(|r| r == top) {
                roots.push(top.to_owned());
            }
        }
        roots
    }

    fn extract_trunk_copied_names(index_html: &str) -> Vec<String> {
        let mut copied = Vec::new();
        for line in index_html.lines() {
            let trimmed = line.trim();
            if !trimmed.contains("data-trunk") {
                continue;
            }
            if !trimmed.contains("rel=\"copy-file\"") && !trimmed.contains("rel=\"copy-dir\"") {
                continue;
            }
            if let Some(after_href) = trimmed.split("href=\"").nth(1)
                && let Some(href) = after_href.split('"').next()
                && let Some(name) = href.rsplit('/').next()
                && !name.is_empty()
            {
                copied.push(name.to_owned());
            }
        }
        copied
    }

    #[test]
    fn m111_s6_web_index_copies_fetched_files() {
        let app_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let wasm_src =
            std::fs::read_to_string(app_dir.join("src/wasm_app.rs")).expect("read wasm_app.rs");
        let wasm_prod = wasm_src
            .split("#[cfg(test)]\nmod m111_s6_tests")
            .next()
            .unwrap_or(&wasm_src);
        let index_html =
            std::fs::read_to_string(app_dir.join("index.html")).expect("read index.html");

        let fetched = extract_relative_fetch_roots(wasm_prod);
        assert!(
            !fetched.is_empty(),
            "expected at least one relative fetch in wasm_app.rs"
        );
        let copied = extract_trunk_copied_names(&index_html);

        for name in &fetched {
            assert!(
                copied.iter().any(|c| c == name),
                "wasm_app.rs fetches ./{name} but apps/coursecraft/index.html does not copy it (copied: {copied:?})"
            );
        }
    }

    #[test]
    fn m111_s6_web_catalog_fetch_failure_keeps_previous_and_never_saves() {
        let course = coursecraft_engine::Session::blank("Course").course;
        let mut editor = coursecraft_ui_egui::Editor::new(course);
        editor.set_language("de");

        let mut installed = Vec::new();
        let mut saved = Vec::new();
        apply_web_catalog_outcome(
            &mut editor,
            WebCatalogOutcome::Failed {
                code: "ta".to_owned(),
                previous: "de".to_owned(),
            },
            |code, _| installed.push(code.to_owned()),
            |lang| saved.push(lang.to_owned()),
        );
        assert_eq!(editor.language, "de");
        assert!(installed.is_empty());
        assert!(saved.is_empty());
        let status = editor
            .ui
            .status_message
            .as_ref()
            .map(|(m, _)| m.as_str())
            .unwrap_or_default();
        assert!(
            status.contains("Could not load") && status.contains("ta"),
            "expected English failure message, got: {status:?}"
        );

        // Hostile empty/HTML body disguised as Loaded also keeps previous and never saves.
        editor.ui.status_message = None;
        apply_web_catalog_outcome(
            &mut editor,
            WebCatalogOutcome::Loaded {
                setting: "kn".to_owned(),
                code: "kn".to_owned(),
                tsv: "<!doctype html><html>404</html>".to_owned(),
            },
            |code, _| installed.push(code.to_owned()),
            |lang| saved.push(lang.to_owned()),
        );
        assert_eq!(editor.language, "de");
        assert!(installed.is_empty());
        assert!(saved.is_empty());
        let status = editor
            .ui
            .status_message
            .as_ref()
            .map(|(m, _)| m.as_str())
            .unwrap_or_default();
        assert!(
            status.contains("Could not load") && status.contains("kn"),
            "expected English failure message for HTML/empty body, got: {status:?}"
        );

        // Valid TSV applies and persists.
        apply_web_catalog_outcome(
            &mut editor,
            WebCatalogOutcome::Loaded {
                setting: "kn".to_owned(),
                code: "kn".to_owned(),
                tsv: "# header\n\tFile\tಫೈಲ್\n".to_owned(),
            },
            |code, _| installed.push(code.to_owned()),
            |lang| saved.push(lang.to_owned()),
        );
        assert_eq!(editor.language, "kn");
        assert_eq!(installed, vec!["kn"]);
        assert_eq!(saved, vec!["kn"]);
    }
}
