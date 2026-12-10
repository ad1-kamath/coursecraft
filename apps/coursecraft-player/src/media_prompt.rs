//! The control the web player shows when media did not start by itself.
//!
//! Two different problems, two different controls (neither is "media ended"):
//!
//! * the browser blocked autoplay: a message and a **tap to play** button;
//! * the file failed to load: an error and a **Retry** button.
//!
//! The control is a real DOM button, so it is keyboard and screen-reader
//! accessible, and its click is the user gesture the browser wants before it
//! will play sound.

use coursecraft_playback::MediaFailure;

/// Chrome string keys for the message and the button of a [`MediaFailure`].
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
#[must_use]
pub(crate) fn prompt_keys(failure: MediaFailure) -> (&'static str, &'static str) {
    match failure {
        MediaFailure::AutoplayBlocked => ("mediaBlocked", "mediaTapToPlay"),
        MediaFailure::LoadFailed => ("mediaLoadFailed", "mediaRetry"),
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static TAPPED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    static SHOWN: std::cell::RefCell<Option<(String, MediaFailure)>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(target_arch = "wasm32")]
const PROMPT_ID: &str = "coursecraft_media_prompt";

/// The object the learner tapped (Retry or tap to play) since the last call.
#[cfg(target_arch = "wasm32")]
pub(crate) fn take_tapped() -> Option<String> {
    TAPPED.with(|tapped| {
        let mut tapped = tapped.try_borrow_mut().ok()?;
        if tapped.is_empty() {
            None
        } else {
            Some(tapped.remove(0))
        }
    })
}

/// Make the page show the control for `issue`, or none when it is `None`.
/// Cheap when nothing changed.
#[cfg(target_arch = "wasm32")]
pub(crate) fn sync(
    issue: Option<(&str, MediaFailure)>,
    course: &coursecraft_course::Course,
    ctx: &egui::Context,
) {
    let wanted = issue.map(|(object, failure)| (object.to_owned(), failure));
    let unchanged = SHOWN.with(|shown| shown.try_borrow().is_ok_and(|shown| *shown == wanted));
    if unchanged {
        return;
    }
    remove();
    if let Some((object, failure)) = &wanted {
        show(object, *failure, course, ctx);
    }
    SHOWN.with(|shown| {
        if let Ok(mut shown) = shown.try_borrow_mut() {
            *shown = wanted;
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn remove() {
    if let Some(element) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(PROMPT_ID))
    {
        element.remove();
    }
}

#[cfg(target_arch = "wasm32")]
fn show(
    object: &str,
    failure: MediaFailure,
    course: &coursecraft_course::Course,
    ctx: &egui::Context,
) {
    use eframe::wasm_bindgen::{JsCast as _, closure::Closure};

    let (message_key, button_key) = prompt_keys(failure);
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Some(body) = document.body() else {
        return;
    };
    let Ok(bar) = document.create_element("div") else {
        return;
    };
    let _ = bar.set_attribute("id", PROMPT_ID);
    let _ = bar.set_attribute(
        "role",
        if failure == MediaFailure::LoadFailed {
            "alert"
        } else {
            "status"
        },
    );
    let _ = bar.set_attribute(
        "style",
        "position:fixed;left:50%;bottom:72px;transform:translateX(-50%);z-index:2147483000;\
         display:flex;align-items:center;gap:12px;max-width:90vw;padding:10px 14px;\
         border-radius:8px;background:rgba(14,14,16,0.92);color:#e8eaed;\
         font:14px system-ui,-apple-system,'Segoe UI',sans-serif;",
    );
    if let Ok(text) = document.create_element("span") {
        text.set_text_content(Some(course.chrome_string(message_key)));
        let _ = bar.append_child(&text);
    }
    if let Ok(button) = document.create_element("button") {
        button.set_text_content(Some(course.chrome_string(button_key)));
        let _ = button.set_attribute("type", "button");
        let _ = button.set_attribute(
            "style",
            "padding:6px 14px;border:0;border-radius:6px;background:#e8eaed;color:#0E0E10;\
             font:inherit;font-weight:600;cursor:pointer;",
        );
        let object = object.to_owned();
        let ctx = ctx.clone();
        let tap = Closure::<dyn FnMut()>::wrap(Box::new(move || {
            TAPPED.with(|tapped| {
                if let Ok(mut tapped) = tapped.try_borrow_mut() {
                    tapped.push(object.clone());
                }
            });
            ctx.request_repaint();
        }));
        let _ = button.add_event_listener_with_callback(
            "click",
            tap.as_ref().unchecked_ref::<js_sys::Function>(),
        );
        // The listener dies with the element; the closure is tiny and one per prompt.
        tap.forget();
        let _ = bar.append_child(&button);
    }
    let _ = body.append_child(&bar);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m89_blocked_autoplay_and_failed_load_get_different_controls() {
        assert_eq!(
            prompt_keys(MediaFailure::AutoplayBlocked),
            ("mediaBlocked", "mediaTapToPlay")
        );
        assert_eq!(
            prompt_keys(MediaFailure::LoadFailed),
            ("mediaLoadFailed", "mediaRetry")
        );
        // Every key is an editable, translatable player string with a default.
        for failure in [MediaFailure::AutoplayBlocked, MediaFailure::LoadFailed] {
            let (message, button) = prompt_keys(failure);
            assert!(coursecraft_course::chrome_string_default(message).is_some());
            assert!(coursecraft_course::chrome_string_default(button).is_some());
        }
        assert_eq!(
            coursecraft_course::chrome_string_default("mediaTapToPlay"),
            Some("Tap to play")
        );
        assert_eq!(
            coursecraft_course::chrome_string_default("mediaRetry"),
            Some("Retry")
        );
    }
}
