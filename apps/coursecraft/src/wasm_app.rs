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
        font_warnings: Vec<coursecraft_publish::FontWarning>,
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
const WEB_PREVIEW_SETTINGS_STORAGE_KEY: &str = "coursecraft:preview_settings";
#[cfg(target_arch = "wasm32")]
const OFF_SLIDE_STORAGE_KEY: &str = "coursecraft:show_off_slide_objects";
#[cfg(target_arch = "wasm32")]
const TIMELINE_SCALE_STORAGE_KEY: &str = "coursecraft:timeline_scale";
#[cfg(target_arch = "wasm32")]
const WEB_LANGUAGE_STORAGE_KEY: &str = "coursecraft:language";
#[cfg(target_arch = "wasm32")]
const WEB_AUTOSAVE_MINUTES_STORAGE_KEY: &str = "coursecraft:autosave_minutes";
#[cfg(target_arch = "wasm32")]
const WEB_TUTORIALS_DONE_STORAGE_KEY: &str = "coursecraft:tutorials_done";

#[cfg(target_arch = "wasm32")]
pub(crate) fn web_tutorials_done() -> Vec<String> {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(WEB_TUTORIALS_DONE_STORAGE_KEY).ok().flatten())
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn persist_web_tutorials_done(ids: &[String]) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten())
        && let Ok(raw) = serde_json::to_string(ids)
    {
        let _ = storage.set_item(WEB_TUTORIALS_DONE_STORAGE_KEY, &raw);
    }
}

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
pub(crate) fn web_timeline_scale() -> coursecraft_ui_egui::TimelineScale {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(TIMELINE_SCALE_STORAGE_KEY).ok().flatten())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn persist_web_timeline_scale(scale: coursecraft_ui_egui::TimelineScale) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten())
        && let Ok(raw) = serde_json::to_string(&scale)
    {
        let _ = storage.set_item(TIMELINE_SCALE_STORAGE_KEY, &raw);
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

/// Name the browser tab, touching the page only when the name changed.
#[cfg(target_arch = "wasm32")]
pub(crate) fn set_tab_title(title: &str) {
    if let Some(document) = web_sys::window().and_then(|w| w.document())
        && document.title() != title
    {
        document.set_title(title);
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn web_preview_settings() -> coursecraft_ui_egui::PreviewSettings {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(WEB_PREVIEW_SETTINGS_STORAGE_KEY).ok().flatten())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn persist_web_preview_settings(settings: coursecraft_ui_egui::PreviewSettings) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten())
        && let Ok(raw) = serde_json::to_string(&settings)
    {
        let _ = storage.set_item(WEB_PREVIEW_SETTINGS_STORAGE_KEY, &raw);
    }
}

/// The autosave interval the author chose in this browser, if any.
#[cfg(target_arch = "wasm32")]
pub(crate) fn web_autosave_minutes() -> Option<u32> {
    let raw = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(WEB_AUTOSAVE_MINUTES_STORAGE_KEY).ok().flatten());
    crate::web_autosave::saved_minutes(raw.as_deref())
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn persist_web_autosave_minutes(minutes: u32) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(WEB_AUTOSAVE_MINUTES_STORAGE_KEY, &minutes.to_string());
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

/// Tagged catalog fetch outcome carrying the monotonic request id assigned by
/// [`WebLanguageState`].
#[cfg(any(target_arch = "wasm32", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WebCatalogMessage {
    pub request_id: u64,
    pub outcome: WebCatalogOutcome,
}

/// In-flight catalog request produced by [`WebLanguageState::request`].
#[cfg(any(target_arch = "wasm32", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingCatalogRequest {
    pub id: u64,
    pub setting: String,
    pub code: String,
}

/// What the web host should do after the user (or startup) asks for a language.
#[cfg(any(target_arch = "wasm32", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WebLanguageAction {
    /// Catalog is already loaded: switch immediately and save.
    ApplyNow { setting: String },
    /// Catalog must be fetched; keep displaying the current language until it arrives.
    Fetch(PendingCatalogRequest),
}

/// Pure state machine for the web editor's interface language choice.
///
/// Tracks the currently displayed (loaded) language setting, the newest
/// pending fetch with a monotonic request id, and the set of loaded catalog
/// codes. Only the answer to the newest request can change the language or
/// be persisted.
#[cfg(any(target_arch = "wasm32", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WebLanguageState {
    current_setting: String,
    next_request_id: u64,
    pending: Option<PendingCatalogRequest>,
    loaded: std::collections::BTreeSet<String>,
}

#[cfg(any(target_arch = "wasm32", test))]
impl WebLanguageState {
    pub(crate) fn new(initial_setting: &str) -> Self {
        let mut loaded = std::collections::BTreeSet::new();
        loaded.insert(String::new());
        loaded.insert("en".to_owned());
        loaded.insert("pseudo".to_owned());
        Self {
            current_setting: coursecraft_ui_egui::i18n::normalize(initial_setting),
            next_request_id: 1,
            pending: None,
            loaded,
        }
    }

    pub(crate) fn current_setting(&self) -> &str {
        &self.current_setting
    }

    #[cfg(test)]
    pub(crate) fn pending_id(&self) -> Option<u64> {
        self.pending.as_ref().map(|p| p.id)
    }

    pub(crate) fn is_loaded(&self, code: &str) -> bool {
        let lower = code.trim().to_ascii_lowercase();
        lower.is_empty() || lower == "en" || lower == "pseudo" || self.loaded.contains(&lower)
    }

    pub(crate) fn mark_loaded(&mut self, code: &str) {
        let lower = code.trim().to_ascii_lowercase();
        if !lower.is_empty() {
            self.loaded.insert(lower);
        }
    }

    /// Ask to switch to `setting` (whose resolved locale code is `code`).
    /// Advances the request id so any earlier in-flight response is ignored.
    pub(crate) fn request(
        &mut self,
        setting: &str,
        code: &str,
        externally_loaded: bool,
    ) -> WebLanguageAction {
        let id = self.next_request_id;
        self.next_request_id = self.next_request_id.saturating_add(1);
        let setting = coursecraft_ui_egui::i18n::normalize(setting);
        let code = code.trim().to_ascii_lowercase();
        if externally_loaded {
            self.mark_loaded(&code);
        }
        if self.is_loaded(&code) {
            self.pending = None;
            self.current_setting.clone_from(&setting);
            return WebLanguageAction::ApplyNow { setting };
        }
        let req = PendingCatalogRequest { id, setting, code };
        self.pending = Some(req.clone());
        WebLanguageAction::Fetch(req)
    }

    /// Check whether `msg` answers the newest pending request and clear it if so.
    /// Returns `None` for any stale response.
    fn accept_pending(&mut self, request_id: u64, code: &str) -> Option<PendingCatalogRequest> {
        let lower = code.trim().to_ascii_lowercase();
        let matches = self
            .pending
            .as_ref()
            .is_some_and(|p| p.id == request_id && p.code == lower);
        if matches { self.pending.take() } else { None }
    }
}

/// True when `tsv` is a complete, well-formed catalog for `code` (header, valid
/// rows throughout, trailing newline, and matching `# end-of-catalog <count>`).
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn catalog_tsv_is_valid(code: &str, tsv: &str) -> bool {
    coursecraft_ui_egui::i18n::validate_catalog_tsv(code, tsv).is_ok()
}

/// Pick the loaded fallback language when a catalog fetch fails or its body is invalid.
#[cfg(test)]
fn fallback_language(
    editor: &coursecraft_ui_egui::Editor,
    failed_code: &str,
    previous: &str,
) -> String {
    let failed = coursecraft_ui_egui::i18n::resolve(failed_code);
    if !previous.is_empty() && coursecraft_ui_egui::i18n::resolve(previous) != failed {
        return previous.to_owned();
    }
    if !editor.previous_language.is_empty()
        && coursecraft_ui_egui::i18n::resolve(&editor.previous_language) != failed
    {
        return editor.previous_language.clone();
    }
    if !editor.language.is_empty() && coursecraft_ui_egui::i18n::resolve(&editor.language) != failed
    {
        return editor.language.clone();
    }
    "en".to_owned()
}

/// Apply a tagged catalog fetch response through [`WebLanguageState`].
///
/// Stale responses (wrong `request_id` or `code`) are dropped silently even if
/// their body is valid. Invalid or failed responses leave the current language
/// untouched, report the problem in English, and never call `save`.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn apply_web_catalog_message(
    editor: &mut coursecraft_ui_egui::Editor,
    lang_state: &mut WebLanguageState,
    msg: WebCatalogMessage,
    install: impl FnOnce(&str, &str),
    save: impl FnOnce(&str),
) {
    match msg.outcome {
        WebCatalogOutcome::Loaded { setting, code, tsv } => {
            let Some(pending) = lang_state.accept_pending(msg.request_id, &code) else {
                return;
            };
            if !catalog_tsv_is_valid(&pending.code, &tsv) {
                let keep = lang_state.current_setting().to_owned();
                editor.set_language(&keep);
                report_catalog_problem(editor, &pending.code);
                return;
            }
            let target_setting = if setting.is_empty() {
                pending.setting
            } else {
                setting
            };
            install(&pending.code, &tsv);
            editor.ui.start_notice = None;
            lang_state.mark_loaded(&pending.code);
            lang_state.current_setting = coursecraft_ui_egui::i18n::normalize(&target_setting);
            editor.set_language(&lang_state.current_setting);
            save(&editor.language);
        }
        WebCatalogOutcome::Failed { code, .. } => {
            let Some(pending) = lang_state.accept_pending(msg.request_id, &code) else {
                return;
            };
            let keep = lang_state.current_setting().to_owned();
            editor.set_language(&keep);
            report_catalog_problem(editor, &pending.code);
        }
    }
}

/// Say that a language file could not be loaded, in the status bar and on the start
/// page, which has no status bar.
#[cfg(any(target_arch = "wasm32", test))]
fn report_catalog_problem(editor: &mut coursecraft_ui_egui::Editor, code: &str) {
    let message =
        format!("Could not load the \"{code}\" language file. Staying in the previous language.");
    editor.ui.start_notice = Some(message.clone());
    editor.set_status(message);
}

/// Apply the result of a web locale catalog fetch without a request-id state machine.
///
/// On failure or invalid/incomplete body, the editor returns to a loaded fallback
/// language, reports the problem in English, and never calls `save`.
#[cfg(test)]
pub(crate) fn apply_web_catalog_outcome(
    editor: &mut coursecraft_ui_egui::Editor,
    outcome: WebCatalogOutcome,
    install: impl FnOnce(&str, &str),
    save: impl FnOnce(&str),
) {
    match outcome {
        WebCatalogOutcome::Loaded { setting, code, tsv } => {
            if !catalog_tsv_is_valid(&code, &tsv) {
                let failed = coursecraft_ui_egui::i18n::resolve(&code);
                if coursecraft_ui_egui::i18n::resolve(&editor.language) == failed {
                    let keep = fallback_language(editor, &code, "");
                    editor.set_language(&keep);
                }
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
            let keep = fallback_language(editor, &code, &previous);
            editor.set_language(&keep);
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
    req: PendingCatalogRequest,
    previous: String,
    tx: std::sync::mpsc::Sender<WebCatalogMessage>,
) {
    let code = req.code.trim().to_ascii_lowercase();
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
    let request_id = req.id;
    let setting = req.setting;
    let url = format!("./locales/{code}/coursecraft.tsv");
    let request = ehttp::Request::get(&url);
    ehttp::fetch(request, move |result| {
        let outcome = match result {
            Ok(response) if response.ok => match std::str::from_utf8(&response.bytes) {
                Ok(text) if catalog_tsv_is_valid(&code, text) => WebCatalogOutcome::Loaded {
                    setting,
                    code,
                    tsv: text.to_owned(),
                },
                _ => WebCatalogOutcome::Failed { code, previous },
            },
            _ => WebCatalogOutcome::Failed { code, previous },
        };
        let _ = tx.send(WebCatalogMessage {
            request_id,
            outcome,
        });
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
        editor.player_size = Some(player_bundle::packed_size);
        // Pack files can be opened and downloaded; there is no library folder.
        editor.set_theme_pack_support(false);
        editor.set_preview_device(web_preview_device());
        editor.set_preview_settings(web_preview_settings());
        editor.set_browser_autosave(true);
        editor.ui.timeline_scale = web_timeline_scale();
        if let Some(minutes) = web_autosave_minutes() {
            let slide = editor.ui.prefs.default_slide;
            editor.set_preferences(minutes, slide);
        }
        editor.ui.prefs.show_off_slide_objects = web_sys::window()
            .and_then(|window| window.local_storage().ok().flatten())
            .and_then(|storage| storage.get_item(OFF_SLIDE_STORAGE_KEY).ok().flatten())
            .as_deref()
            != Some("false");
        editor.set_coach_marks_done(false);
        let tutorials_done = web_tutorials_done();
        editor.set_tutorials_done(tutorials_done.clone());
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
        let (autosave_tx, autosave_rx) = std::sync::mpsc::channel();
        let web_autosave =
            crate::web_autosave::WebAutosave::new(crate::web_autosave::store::new_id());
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
                    let mut lang_state = WebLanguageState::new(&editor.language);
                    let previous_lang = editor.language.clone();
                    let requested = web_language().unwrap_or_else(|| editor.language.clone());
                    let start_lang = coursecraft_ui_egui::i18n::resolve(&requested);
                    let start_code = coursecraft_ui_egui::i18n::I18N.code(start_lang).to_owned();
                    let loaded = coursecraft_ui_egui::i18n::is_catalog_loaded(&start_code);
                    match lang_state.request(&requested, &start_code, loaded) {
                        WebLanguageAction::ApplyNow { setting } => {
                            editor.set_language(&setting);
                        }
                        WebLanguageAction::Fetch(req) => {
                            fetch_ui_catalog(
                                cc.egui_ctx.clone(),
                                req,
                                previous_lang,
                                catalog_tx.clone(),
                            );
                        }
                    }
                    coursecraft_ui_egui::coursecraft_render::apply_style(
                        &cc.egui_ctx,
                        resolve_web_theme(&cc.egui_ctx),
                    );
                    crate::web_autosave::store::hold(web_autosave.id.clone());
                    crate::web_autosave::store::find(
                        web_autosave.id.clone(),
                        autosave_tx.clone(),
                        cc.egui_ctx.clone(),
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
                        lang_state,
                        web_unsaved,
                        web_dirty,
                        web_autosave,
                        autosave_tx,
                        autosave_rx,
                        web_publish: None,
                        web_tutorials_done: tutorials_done,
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
                let course = match self.editor.course_to_publish(&scope) {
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
                    Ok((files, font_warnings)) => {
                        self.editor.set_publish_progress_info(web_progress(0.0));
                        self.web_publish = Some(WebPublishJob::Zipping {
                            standard,
                            zipper: coursecraft_publish::PackageZipper::new(files),
                            font_warnings,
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
                font_warnings,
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
                    self.web_publish = Some(WebPublishJob::Zipping {
                        standard,
                        zipper,
                        font_warnings,
                    });
                    ctx.request_repaint();
                }
                Ok(coursecraft_publish::ZipStep::Done(bytes)) => {
                    let stem = sanitize_filename_stem(&self.editor.session.course.title, "course");
                    let extension = publish::package_standard(standard).extension();
                    let file_name = format!("{stem}-{}.{extension}", standard.file_stem());
                    match web_download_bytes(&file_name, &bytes, "application/zip") {
                        Ok(()) => self.editor.set_publish_success_with_fonts(
                            file_name,
                            bytes.len() as u64,
                            Vec::new(),
                            font_warnings,
                            Vec::new(),
                        ),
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
        self.editor.flush_pending_edits();
        if self.editor.has_unsaved_dialog_edits() {
            self.web_unsaved.pending = Some(action);
            return;
        }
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
            web_state::WebPendingAction::StartTutorial(id) => {
                if self.editor.start_tutorial(id) {
                    self.web_unsaved.reset_for_new(self.editor.session.revision);
                }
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
                    self.editor.set_project_media(into_arc_media(project.media));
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
        // A Windows checkout may have CRLF line ends.
        let wasm_src = wasm_src.replace("\r\n", "\n");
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

        // Valid complete catalog applies and persists.
        apply_web_catalog_outcome(
            &mut editor,
            WebCatalogOutcome::Loaded {
                setting: "kn".to_owned(),
                code: "kn".to_owned(),
                tsv: "# Kannada (kn) interface catalog for CourseCraft.\n\tFile\tಫೈಲ್\n# end-of-catalog 1\n"
                    .to_owned(),
            },
            |code, _| installed.push(code.to_owned()),
            |lang| saved.push(lang.to_owned()),
        );
        assert_eq!(editor.language, "kn");
        assert_eq!(installed, vec!["kn"]);
        assert_eq!(saved, vec!["kn"]);
    }

    #[test]
    fn m111_f3_web_language_state_rejects_stale_valid_catalog() {
        let course = coursecraft_engine::Session::blank("Course").course;
        let mut editor = coursecraft_ui_egui::Editor::new(course);
        editor.set_language("de");
        let mut state = WebLanguageState::new("de");
        state.mark_loaded("de");
        state.mark_loaded("fr");

        // User requests Tamil (slow fetch in flight). Current language stays de.
        let req_ta = match state.request("ta", "ta", false) {
            WebLanguageAction::Fetch(req) => req,
            WebLanguageAction::ApplyNow { .. } => panic!("ta should fetch"),
        };
        assert_eq!(state.current_setting(), "de");
        assert_eq!(state.pending_id(), Some(req_ta.id));

        // User switches to French (already loaded): applies immediately, clears pending.
        assert_eq!(
            state.request("fr", "fr", true),
            WebLanguageAction::ApplyNow {
                setting: "fr".to_owned()
            }
        );
        editor.set_language("fr");
        assert_eq!(state.current_setting(), "fr");
        assert_eq!(state.pending_id(), None);

        // Late valid complete Tamil catalog arrives: must be ignored.
        let mut installed = Vec::new();
        let mut saved = Vec::new();
        let valid_ta =
            "# Tamil (ta) interface catalog for CourseCraft.\n\tFile\tகோப்பு\n# end-of-catalog 1\n";
        apply_web_catalog_message(
            &mut editor,
            &mut state,
            WebCatalogMessage {
                request_id: req_ta.id,
                outcome: WebCatalogOutcome::Loaded {
                    setting: "ta".to_owned(),
                    code: "ta".to_owned(),
                    tsv: valid_ta.to_owned(),
                },
            },
            |code, _| installed.push(code.to_owned()),
            |lang| saved.push(lang.to_owned()),
        );
        assert_eq!(editor.language, "fr");
        assert_eq!(state.current_setting(), "fr");
        assert!(installed.is_empty());
        assert!(saved.is_empty());
    }

    #[test]
    fn m111_f3_web_language_state_two_pending_only_newest_wins() {
        let course = coursecraft_engine::Session::blank("Course").course;
        let mut editor = coursecraft_ui_egui::Editor::new(course);
        editor.set_language("en");
        let mut state = WebLanguageState::new("en");

        let req_ta = match state.request("ta", "ta", false) {
            WebLanguageAction::Fetch(req) => req,
            WebLanguageAction::ApplyNow { .. } => panic!("ta should fetch"),
        };
        let req_kn = match state.request("kn", "kn", false) {
            WebLanguageAction::Fetch(req) => req,
            WebLanguageAction::ApplyNow { .. } => panic!("kn should fetch"),
        };
        assert_ne!(req_ta.id, req_kn.id);

        let mut installed = Vec::new();
        let mut saved = Vec::new();
        // Old ta fails late: must NOT overwrite pending kn or show an error.
        apply_web_catalog_message(
            &mut editor,
            &mut state,
            WebCatalogMessage {
                request_id: req_ta.id,
                outcome: WebCatalogOutcome::Failed {
                    code: "ta".to_owned(),
                    previous: "en".to_owned(),
                },
            },
            |code, _| installed.push(code.to_owned()),
            |lang| saved.push(lang.to_owned()),
        );
        assert!(editor.ui.status_message.is_none());
        assert_eq!(state.pending_id(), Some(req_kn.id));

        // Newest kn arrives valid and complete: installs, switches, persists.
        let valid_kn =
            "# Kannada (kn) interface catalog for CourseCraft.\n\tFile\tಫೈಲ್\n# end-of-catalog 1\n";
        apply_web_catalog_message(
            &mut editor,
            &mut state,
            WebCatalogMessage {
                request_id: req_kn.id,
                outcome: WebCatalogOutcome::Loaded {
                    setting: "kn".to_owned(),
                    code: "kn".to_owned(),
                    tsv: valid_kn.to_owned(),
                },
            },
            |code, _| installed.push(code.to_owned()),
            |lang| saved.push(lang.to_owned()),
        );
        assert_eq!(editor.language, "kn");
        assert_eq!(state.current_setting(), "kn");
        assert!(state.is_loaded("kn"));
        assert_eq!(installed, vec!["kn"]);
        assert_eq!(saved, vec!["kn"]);
    }

    #[test]
    fn a_failed_language_download_is_said_on_the_start_page_until_one_loads() {
        let mut editor =
            coursecraft_ui_egui::Editor::new(coursecraft_engine::Session::blank("C").course);
        let mut state = WebLanguageState::new("en");
        let ask = |state: &mut WebLanguageState| match state.request("kn", "kn", false) {
            WebLanguageAction::Fetch(req) => req.id,
            WebLanguageAction::ApplyNow { .. } => 0,
        };
        let answer = |tsv: &str| WebCatalogOutcome::Loaded {
            setting: "kn".to_owned(),
            code: "kn".to_owned(),
            tsv: tsv.to_owned(),
        };
        for (tsv, noticed) in [
            ("<html>404</html>", true),
            (
                "# Kannada (kn) interface catalog for CourseCraft.\n\tFile\tಫೈಲ್\n# end-of-catalog 1\n",
                false,
            ),
        ] {
            let request_id = ask(&mut state);
            let msg = WebCatalogMessage {
                request_id,
                outcome: answer(tsv),
            };
            apply_web_catalog_message(&mut editor, &mut state, msg, |_, _| {}, |_| {});
            assert_eq!(editor.ui.start_notice.is_some(), noticed);
        }
    }

    #[test]
    fn m111_f3_web_catalog_validator_hostile_and_real_catalogs() {
        // Hostile: missing header, wrong header, HTML with tabs, cut row, missing marker,
        // mismatched row count, zero rows, garbage row between header and marker.
        assert!(!catalog_tsv_is_valid("ta", ""));
        assert!(!catalog_tsv_is_valid(
            "ta",
            "<html>\n\t<head>\t<title>404</title>\n\t</head>\n</html>\n"
        ));
        assert!(!catalog_tsv_is_valid(
            "ta",
            "# Tamil (ta) interface catalog for CourseCraft.\n\tFile\tகோப்பு\n\tSave\tசே"
        ));
        assert!(!catalog_tsv_is_valid(
            "ta",
            "# Tamil (ta) interface catalog for CourseCraft.\n\tFile\tகோப்பு\n"
        ));
        assert!(!catalog_tsv_is_valid(
            "ta",
            "# Tamil (ta) interface catalog for CourseCraft.\n\tFile\tகோப்பு\n# end-of-catalog 2\n"
        ));
        assert!(!catalog_tsv_is_valid(
            "ta",
            "# Tamil (ta) interface catalog for CourseCraft.\n# end-of-catalog 0\n"
        ));
        assert!(!catalog_tsv_is_valid(
            "ta",
            "# German (de) interface catalog for CourseCraft.\n\tFile\tDatei\n# end-of-catalog 1\n"
        ));
        assert!(!catalog_tsv_is_valid(
            "ta",
            "# Tamil (ta) interface catalog for CourseCraft.\n<div>oops</div>\n\tFile\tகோப்பு\n# end-of-catalog 1\n"
        ));

        // All 26 real repository catalogs pass strict validation.
        let locales_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales");
        let mut checked = 0usize;
        for &code in coursecraft_ui_egui::i18n::OFFERED {
            let path = locales_dir.join(code).join("coursecraft.tsv");
            let tsv = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let res = coursecraft_ui_egui::i18n::validate_catalog_tsv(code, &tsv);
            assert!(res.is_ok(), "{code} catalog failed validation: {res:?}");
            checked += 1;
        }
        assert_eq!(checked, 26);

        // Older catalog without closing marker still loads via install_runtime_catalog.
        let old = "# Test\n\tSave\tSpeichern\n";
        assert!(!catalog_tsv_is_valid("de", old));
        let gen_before = coursecraft_ui_egui::i18n::catalog_generation();
        coursecraft_ui_egui::i18n::install_runtime_catalog("zz-old", old);
        assert!(coursecraft_ui_egui::i18n::catalog_generation() > gen_before);
    }
}
