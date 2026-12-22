//! Error screens for the web player: a panic, or a start-up failure, never leaves a
//! blank page or a spinner.
//!
//! Before the course has loaded there are no chrome strings, so the English text
//! below is used. Once the course is parsed, its (editable, translatable) strings
//! `playerError` and `reloadPage` replace it, and the panic hook reads them from
//! [`set_strings`].

/// Message shown when the player has stopped, before the course supplies its own.
pub(crate) const FALLBACK_MESSAGE: &str =
    "Something went wrong with this course. Reload the page to try again.";
/// Label of the reload button, before the course supplies its own.
pub(crate) const FALLBACK_RELOAD: &str = "Reload";

/// The two strings an error screen shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ErrorStrings {
    /// What went wrong, in one sentence.
    pub message: String,
    /// Label of the reload button.
    pub reload: String,
}

/// The strings to show: the course's when it supplied non-empty ones, else English.
#[must_use]
pub(crate) fn error_strings(course: Option<(&str, &str)>) -> ErrorStrings {
    let (message, reload) = course.unwrap_or_default();
    ErrorStrings {
        message: if message.trim().is_empty() {
            FALLBACK_MESSAGE.to_owned()
        } else {
            message.to_owned()
        },
        reload: if reload.trim().is_empty() {
            FALLBACK_RELOAD.to_owned()
        } else {
            reload.to_owned()
        },
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static STRINGS: std::cell::RefCell<Option<(String, String)>> =
        const { std::cell::RefCell::new(None) };
}

/// Remember the course's error strings for the panic hook.
#[cfg(target_arch = "wasm32")]
pub(crate) fn set_strings(course: &coursecraft_course::Course) {
    let pair = (
        course.chrome_string("playerError").to_owned(),
        course.chrome_string("reloadPage").to_owned(),
    );
    STRINGS.with(|slot| {
        if let Ok(mut slot) = slot.try_borrow_mut() {
            *slot = Some(pair);
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn current_strings() -> ErrorStrings {
    STRINGS.with(|slot| {
        let guard = slot.try_borrow().ok();
        let pair = guard.as_deref().and_then(Option::as_ref);
        error_strings(pair.map(|(m, r)| (m.as_str(), r.as_str())))
    })
}

/// Cover the page with the error text and a Reload button. Safe to call twice
/// and never panics: a failure to draw is ignored.
#[cfg(target_arch = "wasm32")]
pub(crate) fn show_error_overlay() {
    use eframe::wasm_bindgen::{JsCast as _, closure::Closure};

    let strings = current_strings();
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    if document.get_element_by_id("coursecraft_error").is_some() {
        return;
    }
    let Some(body) = document.body() else {
        return;
    };
    let Ok(overlay) = document.create_element("div") else {
        return;
    };
    let _ = overlay.set_attribute("id", "coursecraft_error");
    let _ = overlay.set_attribute("role", "alert");
    let _ = overlay.set_attribute(
        "style",
        "position:fixed;inset:0;z-index:2147483647;display:flex;flex-direction:column;\
         align-items:center;justify-content:center;gap:14px;padding:24px;text-align:center;\
         background:#0E0E10;color:#e8eaed;font:15px system-ui,-apple-system,'Segoe UI',sans-serif;",
    );
    let Ok(text) = document.create_element("p") else {
        return;
    };
    text.set_text_content(Some(&strings.message));
    let _ = text.set_attribute("style", "margin:0;max-width:420px;line-height:1.45;");
    let _ = overlay.append_child(&text);
    if let Ok(button) = document.create_element("button") {
        button.set_text_content(Some(&strings.reload));
        let _ = button.set_attribute("type", "button");
        let _ = button.set_attribute(
            "style",
            "padding:9px 20px;border:0;border-radius:6px;background:#e8eaed;color:#0E0E10;\
             font:inherit;font-weight:600;cursor:pointer;",
        );
        let reload = Closure::<dyn FnMut()>::wrap(Box::new(|| {
            if let Some(window) = web_sys::window() {
                let _ = window.location().reload();
            }
        }));
        let _ = button.add_event_listener_with_callback(
            "click",
            reload.as_ref().unchecked_ref::<js_sys::Function>(),
        );
        // The page is being replaced by the reload; the closure lives until then.
        reload.forget();
        let _ = overlay.append_child(&button);
    }
    let _ = body.append_child(&overlay);
}

/// Install the panic hook that draws the error overlay, chaining to whatever hook
/// was there. Call before `eframe::WebRunner::new`, so eframe's own hook (which
/// logs the panic and stops the app) chains to this one.
#[cfg(target_arch = "wasm32")]
pub(crate) fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        show_error_overlay();
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m89_error_screen_uses_the_course_strings_or_english() {
        let fallback = error_strings(None);
        assert_eq!(fallback.message, FALLBACK_MESSAGE);
        assert_eq!(fallback.reload, FALLBACK_RELOAD);
        let course = error_strings(Some(("Un problème est survenu.", "Recharger")));
        assert_eq!(course.message, "Un problème est survenu.");
        assert_eq!(course.reload, "Recharger");
        // An author who blanks a string never gets an empty error screen.
        let blank = error_strings(Some(("  ", "")));
        assert_eq!(blank.message, FALLBACK_MESSAGE);
        assert_eq!(blank.reload, FALLBACK_RELOAD);
    }

    #[test]
    fn m89_launch_page_never_spins_forever() {
        let html = include_str!("../index.html");
        let js = include_str!("../loading_guard.js");
        assert!(html.contains("<noscript>"), "no JavaScript message");
        assert!(html.contains("coursecraft_loading_reload"), "reload button");
        assert!(html.contains("loading_guard.js"));
        assert!(js.contains("unhandledrejection"));
        assert!(js.contains("addEventListener(\"error\""));
        assert!(js.contains("LOAD_TIMEOUT_MS = 90000"), "load timeout");
        assert!(
            !js.contains("Check your connection"),
            "an offline review page has no connection to check"
        );
        assert!(
            js.contains("cc-failed"),
            "an earlier failure message is never replaced by the timeout"
        );
        assert!(js.contains("location.reload()"));
    }

    #[test]
    fn m89_error_strings_are_in_the_course_chrome_table() {
        for key in ["playerError", "reloadPage", "trackingOff", "reloadToRecord"] {
            assert!(
                coursecraft_course::chrome_string_default(key).is_some(),
                "{key}"
            );
        }
    }
}
