//! `coursecraft-player`: plays a course on the desktop (eframe/wgpu) or in the
//! browser (the same code compiled to wasm and served by trunk).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

#[cfg(target_arch = "wasm32")]
mod a11y;
#[cfg(any(target_arch = "wasm32", test))]
mod a11y_dialog;
#[cfg(any(target_arch = "wasm32", test))]
mod a11y_radio;
mod app;

#[cfg(any(target_arch = "wasm32", test))]
fn page_language(tag: Option<&str>) -> (String, &'static str) {
    let lang = tag
        .and_then(coursecraft_course::normalize_language_tag)
        .unwrap_or_else(|| "en".into());
    let dir = if coursecraft_course::language_is_right_to_left(&lang) {
        "rtl"
    } else {
        "ltr"
    };
    (lang, dir)
}

#[cfg(any(target_arch = "wasm32", test))]
fn initial_page_language(
    lang: Option<&str>,
    dir: Option<&str>,
) -> (Option<String>, Option<&'static str>) {
    let (default_lang, default_dir) = page_language(lang);
    (
        lang.is_none().then_some(default_lang),
        dir.is_none().then_some(default_dir),
    )
}

#[test]
fn m104_s1_page_language() {
    assert_eq!(
        initial_page_language(Some("he-IL"), Some("rtl")),
        (None, None)
    );
    assert_eq!(
        initial_page_language(Some("he-IL"), None),
        (None, Some("rtl"))
    );
    assert_eq!(
        initial_page_language(None, None),
        (Some("en".into()), Some("ltr"))
    );
    for tag in ["he-IL", "  he-IL "] {
        assert_eq!(page_language(Some(tag)), ("he-IL".into(), "rtl"));
    }
    assert_eq!(page_language(Some("ar/invalid")), ("en".into(), "ltr"));
}
#[cfg(any(target_arch = "wasm32", test))]
mod caption_menu_dom;
mod caption_prefs;
#[cfg(all(target_arch = "wasm32", feature = "conformance-hook"))]
mod drive;
#[cfg(any(target_arch = "wasm32", test))]
mod errors;
mod js_bridge;
#[cfg(not(target_arch = "wasm32"))]
mod js_native;
mod languages;
#[cfg(any(target_arch = "wasm32", test))]
mod lifecycle;
#[cfg(target_arch = "wasm32")]
mod lms;
mod load;
#[cfg(target_arch = "wasm32")]
mod lrs;
#[cfg(target_arch = "wasm32")]
mod lti;
mod media;
#[cfg(any(target_arch = "wasm32", test))]
mod media_prompt;
mod open;
mod player_prefs;
#[cfg(target_arch = "wasm32")]
mod print;
// Browser chrome: most of it is exercised only on wasm and in tests.
#[allow(dead_code)]
mod review;
mod swipe;
#[cfg(any(target_arch = "wasm32", test))]
mod video_controls_dom;
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn web_object_key(slide_id: &str, object_id: &str) -> (String, String) {
    (slide_id.to_owned(), object_id.to_owned())
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn web_object_is_pdf(source: &coursecraft_course::WebSource) -> bool {
    matches!(
        source,
        coursecraft_course::WebSource::Folder { entry, .. }
            if std::path::Path::new(entry)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
    )
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn web_object_pdf_link_pos(
    [x, y, _w, h]: [f32; 4],
    viewport_height: Option<f32>,
) -> (f32, f32) {
    let left = x.max(0.0);
    let raw_top = (y + h + 4.0).max(0.0);
    let top = match viewport_height {
        Some(vh) if vh.is_finite() => raw_top.min((vh - 28.0).max(0.0)),
        _ => raw_top,
    };
    (left, top)
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn web_object_sandbox(
    source: &coursecraft_course::WebSource,
    trusted: bool,
    single_file: bool,
) -> Option<&'static str> {
    // The sandbox blocks the browser's PDF viewer, so a PDF is shown without it
    // only when its folder holds nothing else (publish sets `single_file`).
    if web_object_is_pdf(source) && single_file {
        return None;
    }
    match source {
        coursecraft_course::WebSource::Folder { .. } if !trusted => {
            Some("allow-scripts allow-forms allow-popups")
        }
        coursecraft_course::WebSource::Folder { .. }
        | coursecraft_course::WebSource::Url { .. } => {
            Some("allow-scripts allow-same-origin allow-forms allow-popups")
        }
    }
}

/// The sandbox a review copy gives one web-object frame: a lone PDF keeps
/// no sandbox (it blocks the browser's PDF viewer), everything else a
/// review frame mounts is script-only.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn review_web_object_sandbox(
    source: &coursecraft_course::WebSource,
    single_file: bool,
) -> Option<&'static str> {
    if web_object_is_pdf(source) && single_file {
        None
    } else {
        Some("allow-scripts")
    }
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) const WEB_URL_IFRAME_ALLOW: &str =
    "fullscreen; autoplay; encrypted-media; picture-in-picture";

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn web_object_allow(source: &coursecraft_course::WebSource) -> Option<&'static str> {
    match source {
        coursecraft_course::WebSource::Url { .. } => Some(WEB_URL_IFRAME_ALLOW),
        coursecraft_course::WebSource::Folder { .. } => None,
    }
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn web_object_url(source: &coursecraft_course::WebSource) -> String {
    match source {
        coursecraft_course::WebSource::Url { url } => url.clone(),
        coursecraft_course::WebSource::Folder { path, entry } => {
            coursecraft_course::media_url(&format!("{path}/{entry}"))
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod web_object;
#[cfg(any(target_arch = "wasm32", test))]
mod web_resume;

#[cfg(test)]
mod m100_s14a_tests;
#[cfg(test)]
mod m100_s17e_tests;
#[cfg(test)]
mod m94_t3_player_tests;
#[cfg(test)]
mod m95_t6_hidden_base_player_tests;
#[cfg(test)]
mod tests;

use app::PlayerApp;

#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub(crate) const LOADING_OVERLAY_ID: &str = "coursecraft_loading";
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub(crate) const LOADING_SPINNER_ID: &str = "coursecraft_loading_spinner";
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub(crate) const LOADING_TEXT_ID: &str = "coursecraft_loading_text";
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub(crate) const LOADING_START_ERROR: &str =
    "Unable to start the course player. Reload the page or try another browser.";
/// Shown instead when the start failed because the browser has no WebGL.
pub(crate) const LOADING_WEBGL_ERROR: &str = "This course could not start because this browser or device has no WebGL available. \
     Try another browser, or turn on hardware acceleration, then reload the page.";

/// The loading screen's start-failure message for a player that could not
/// start: the WebGL one when the browser has none, the general one otherwise.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub(crate) fn loading_start_error(webgl_available: bool) -> &'static str {
    if webgl_available {
        LOADING_START_ERROR
    } else {
        LOADING_WEBGL_ERROR
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn remove_loading_overlay() {
    if let Some(overlay) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(LOADING_OVERLAY_ID))
    {
        overlay.remove();
    }
}

#[cfg(target_arch = "wasm32")]
fn show_loading_error(message: &str) {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    if let Some(spinner) = document.get_element_by_id(LOADING_SPINNER_ID) {
        spinner.remove();
    }
    // Shows the Reload button the launch page keeps hidden until something fails.
    if let Some(overlay) = document.get_element_by_id(LOADING_OVERLAY_ID) {
        overlay.set_class_name("cc-failed");
        let _ = overlay.set_attribute("role", "alert");
    }
    if let Some(target) = document
        .get_element_by_id(LOADING_TEXT_ID)
        .or_else(|| document.get_element_by_id(LOADING_OVERLAY_ID))
    {
        target.set_text_content(Some(message));
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == js_native::RUN_SCRIPT_FLAG)
    {
        std::process::exit(js_native::run_child_cli());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("CourseCraft player")
            .with_inner_size([1280.0, 768.0]),
        ..Default::default()
    };
    eframe::run_native(
        "CourseCraft player",
        options,
        Box::new(|cc| {
            coursecraft_render::install_fonts(&cc.egui_ctx);
            Ok(Box::new(PlayerApp::new_desktop(std::env::args().skip(1))))
        }),
    )
}

/// Whether a scratch canvas can get a WebGL context. Unknowns (no document,
/// no canvas) count as available so the general start message stands.
#[cfg(target_arch = "wasm32")]
fn webgl_available() -> bool {
    use eframe::wasm_bindgen::{JsCast as _, JsValue};
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return true;
    };
    let Ok(element) = document.create_element("canvas") else {
        return true;
    };
    let Ok(get_context) = js_sys::Reflect::get(element.as_ref(), &JsValue::from_str("getContext"))
    else {
        return true;
    };
    let Ok(get_context) = get_context.dyn_into::<js_sys::Function>() else {
        return true;
    };
    for kind in ["webgl2", "webgl"] {
        if let Ok(context) = get_context.call1(element.as_ref(), &JsValue::from_str(kind))
            && !context.is_null()
            && !context.is_undefined()
        {
            return true;
        }
    }
    false
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast as _;

    // First, so eframe's own panic hook chains to it.
    errors::install_panic_hook();
    // Publishing looks for this in the wasm file to tell a player built from other sources.
    if let Some(root) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
    {
        let _ = root.set_attribute("data-coursecraft-format", coursecraft_course::FORMAT_STAMP);
    }
    wasm_bindgen_futures::spawn_local(async {
        let canvas = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("coursecraft_canvas"))
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok());
        let Some(canvas) = canvas else {
            show_loading_error(LOADING_START_ERROR);
            web_sys::console::error_1(&"coursecraft: canvas #coursecraft_canvas not found".into());
            return;
        };
        if let Err(e) = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(PlayerApp::new_web(cc)))),
            )
            .await
        {
            show_loading_error(loading_start_error(webgl_available()));
            web_sys::console::error_1(&e);
        }
    });
}
