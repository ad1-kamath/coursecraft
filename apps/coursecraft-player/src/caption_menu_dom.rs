//! DOM overlay for the learner's caption (`Aa`) menu on the web player.
//!
//! On the web, `<video>` elements sit in the DOM above the eframe `<canvas>`
//! (`z-index: 10`), so an egui-painted popup on the canvas would be covered by
//! a running video. Mirroring the open menu as a bounded `<div role="menu">` at
//! `z-index: 20` keeps the video visible underneath while keeping the popup
//! clickable.
//!
//! The overlay is for the pointer only and hidden from assistive technology: the
//! rows a screen reader and the keyboard use are those of the access layer, which
//! keep their place and the focus while this one is built again.

use coursecraft_render::CaptionMenuView;

/// Z-index for the DOM caption menu: strictly above `<video>` (`10`) and
/// DOM captions (`11`).
pub(crate) const CAPTION_MENU_Z_INDEX: u32 = 20;

#[cfg(target_arch = "wasm32")]
const MENU_ID: &str = "coursecraft_caption_menu";

fn finite_or(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

/// Sanitized `(left, top, width, height)` in CSS pixels for `view.rect`.
#[must_use]
pub(crate) fn sanitized_rect(view: &CaptionMenuView) -> (f32, f32, f32, f32) {
    let left = finite_or(view.rect.left(), 0.0).max(0.0);
    let top = finite_or(view.rect.top(), 0.0).max(0.0);
    let width = finite_or(view.rect.width(), 176.0).max(1.0);
    let height = finite_or(view.rect.height(), 270.0).max(1.0);
    (left, top, width, height)
}

/// Inline CSS for the `#coursecraft_caption_menu` container.
#[must_use]
pub(crate) fn container_css(view: &CaptionMenuView) -> String {
    let (left, top, width, height) = sanitized_rect(view);
    let [r, g, b, a] = view.bar;
    let alpha = f32::from(a) / 255.0;
    let [tr, tg, tb] = view.text;
    format!(
        "position:fixed;left:{left:.1}px;top:{top:.1}px;width:{width:.1}px;height:{height:.1}px;\
         z-index:{CAPTION_MENU_Z_INDEX};pointer-events:auto;box-sizing:border-box;\
         padding:4px;border-radius:10px;background:rgba({r},{g},{b},{alpha:.3});\
         color:rgb({tr},{tg},{tb});display:flex;flex-direction:column;justify-content:flex-start;\
         box-shadow:0 6px 20px rgba(0,0,0,0.35);font-family:system-ui,-apple-system,'Segoe UI',sans-serif;"
    )
}

/// Inline CSS for one section header (`Caption size` / `Caption background`).
#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn header_css(view: &CaptionMenuView) -> String {
    let [tr, tg, tb] = view.text;
    format!(
        "height:26px;line-height:26px;padding:0 4px;font-size:11px;font-weight:700;\
         color:rgba({tr},{tg},{tb},0.75);user-select:none;white-space:nowrap;overflow:hidden;"
    )
}

/// Where `rect` of the menu goes inside the container. Only a menu with languages places its
/// parts itself, since the languages can stand beside the other rows; else they flow.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub(crate) fn place_css(view: &CaptionMenuView, rect: egui::Rect) -> String {
    if view.languages.is_empty() {
        return String::new();
    }
    let left = finite_or(rect.left() - view.rect.left(), 0.0);
    let top = finite_or(rect.top() - view.rect.top(), 0.0);
    let width = finite_or(rect.width(), 1.0).max(1.0);
    format!("position:absolute;left:{left:.1}px;top:{top:.1}px;width:{width:.1}px;")
}

/// Inline CSS for one row button.
#[must_use]
pub(crate) fn row_button_css(view: &CaptionMenuView, index: usize) -> String {
    let selected = view.is_selected(index);
    let focused = view.keyboard && view.cursor == index;
    let [tr, tg, tb] = view.text;
    let [ar, ag, ab] = view.accent;
    let [fr, fg, fb] = view.accent_fg;
    let bg = if selected {
        format!("rgb({ar},{ag},{ab})")
    } else if focused {
        "rgba(255,255,255,0.10)".to_owned()
    } else {
        "transparent".to_owned()
    };
    let color = if selected {
        format!("rgb({fr},{fg},{fb})")
    } else {
        format!("rgb({tr},{tg},{tb})")
    };
    let outline = if focused {
        "outline:2px solid #4D9DFF;outline-offset:-2px;"
    } else {
        "outline:none;"
    };
    format!(
        "width:100%;height:30px;border:0;border-radius:6px;background:{bg};color:{color};\
         font:13px system-ui,-apple-system,'Segoe UI',sans-serif;text-align:center;\
         cursor:pointer;padding:0 8px;display:flex;align-items:center;justify-content:center;{outline}"
    )
}

#[cfg(target_arch = "wasm32")]
#[derive(PartialEq)]
struct RenderedSnapshot {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    prefs: coursecraft_course::CaptionPrefs,
    languages: Vec<coursecraft_course::CaptionLanguageOption>,
    cursor: usize,
    keyboard: bool,
    bar: [u8; 4],
    text: [u8; 3],
    accent: [u8; 3],
    lang: Option<String>,
}

#[cfg(target_arch = "wasm32")]
impl RenderedSnapshot {
    fn from_view(view: &CaptionMenuView, course: &coursecraft_course::Course) -> Self {
        let (left, top, width, height) = sanitized_rect(view);
        Self {
            left: (left * 10.0).round() as i32,
            top: (top * 10.0).round() as i32,
            width: (width * 10.0).round() as i32,
            height: (height * 10.0).round() as i32,
            prefs: view.prefs,
            languages: view.languages.clone(),
            cursor: view.cursor,
            keyboard: view.keyboard,
            bar: view.bar,
            text: view.text,
            accent: view.accent,
            lang: course.language.clone(),
        }
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static PICKED: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
    static SHOWN: std::cell::RefCell<Option<RenderedSnapshot>> =
        const { std::cell::RefCell::new(None) };
}

/// Drain the next row index picked from the DOM caption menu.
#[cfg(target_arch = "wasm32")]
pub(crate) fn take_picked() -> Option<usize> {
    PICKED.with(|picked| {
        let mut picked = picked.try_borrow_mut().ok()?;
        if picked.is_empty() {
            None
        } else {
            Some(picked.remove(0))
        }
    })
}

/// Synchronize the DOM caption menu overlay with `view` (or remove it when `None`).
/// Cheap when nothing changed.
#[cfg(target_arch = "wasm32")]
pub(crate) fn sync(
    view: Option<&CaptionMenuView>,
    course: &coursecraft_course::Course,
    ctx: &egui::Context,
) {
    let wanted = view.map(|v| RenderedSnapshot::from_view(v, course));
    let unchanged = SHOWN.with(|shown| shown.try_borrow().is_ok_and(|s| *s == wanted));
    if unchanged {
        return;
    }
    remove();
    if let Some(v) = view {
        show(v, course, ctx);
    }
    SHOWN.with(|shown| {
        if let Ok(mut s) = shown.try_borrow_mut() {
            *s = wanted;
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn remove() {
    if let Some(element) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(MENU_ID))
    {
        element.remove();
    }
}

#[cfg(target_arch = "wasm32")]
fn stop_propagation_listener(element: &web_sys::Element, event_name: &str) {
    use eframe::wasm_bindgen::{JsCast as _, closure::Closure};

    let cb = Closure::<dyn FnMut(web_sys::Event)>::wrap(Box::new(move |ev: web_sys::Event| {
        ev.stop_propagation();
    }));
    let _ = element.add_event_listener_with_callback(
        event_name,
        cb.as_ref().unchecked_ref::<js_sys::Function>(),
    );
    // Listener lives as long as the menu element.
    cb.forget();
}

/// A press leaves the focus where it was, since a pick takes these elements away.
#[cfg(target_arch = "wasm32")]
fn keep_focus(element: &web_sys::Element) {
    use eframe::wasm_bindgen::{JsCast as _, closure::Closure};

    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(|ev: web_sys::Event| {
        ev.prevent_default();
    });
    let _ = element.add_event_listener_with_callback(
        "mousedown",
        cb.as_ref().unchecked_ref::<js_sys::Function>(),
    );
    // Listener lives as long as the menu element.
    cb.forget();
}

#[cfg(target_arch = "wasm32")]
fn show(view: &CaptionMenuView, course: &coursecraft_course::Course, ctx: &egui::Context) {
    use eframe::wasm_bindgen::{JsCast as _, closure::Closure};

    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Some(body) = document.body() else {
        return;
    };
    let Ok(menu) = document.create_element("div") else {
        return;
    };
    let _ = menu.set_attribute("id", MENU_ID);
    let _ = menu.set_attribute("aria-hidden", "true");
    let _ = menu.set_attribute("style", &container_css(view));
    // Keep clicks inside the popup from falling through to the canvas outside-click handler.
    stop_propagation_listener(&menu, "pointerdown");
    stop_propagation_listener(&menu, "mousedown");
    keep_focus(&menu);

    let [size_header, bg_header] = coursecraft_render::caption_menu_header_keys();
    let choice_keys = coursecraft_render::caption_menu_choice_keys();
    let header_style = header_css(view);

    let append_header = |key: &str, index: usize| {
        if let Ok(header) = document.create_element("div") {
            header.set_text_content(Some(course.chrome_string(key)));
            let _ = header.set_attribute(
                "style",
                &format!("{header_style}{}", place_css(view, view.header_rect(index))),
            );
            let _ = menu.append_child(&header);
        }
    };

    append_header(size_header, 0);
    let fixed = choice_keys.iter().map(|key| course.chrome_string(key));
    let languages = view.languages.iter().map(|option| option.name.as_str());
    for (index, label) in fixed.chain(languages).enumerate() {
        if index == 4 {
            append_header(bg_header, 1);
        }
        if index == choice_keys.len() {
            append_header(coursecraft_render::CAPTION_LANGUAGE_HEADER_KEY, 2);
        }
        let Ok(button) = document.create_element("button") else {
            continue;
        };
        button.set_text_content(Some(label));
        let _ = button.set_attribute("type", "button");
        let _ = button.set_attribute("tabindex", "-1");
        let _ = button.set_attribute(
            "style",
            &format!(
                "{}{}",
                row_button_css(view, index),
                place_css(view, view.row_rect(index))
            ),
        );
        stop_propagation_listener(&button, "pointerdown");
        stop_propagation_listener(&button, "mousedown");
        keep_focus(&button);

        let ctx = ctx.clone();
        let on_click =
            Closure::<dyn FnMut(web_sys::Event)>::wrap(Box::new(move |ev: web_sys::Event| {
                ev.stop_propagation();
                PICKED.with(|picked| {
                    if let Ok(mut picked) = picked.try_borrow_mut() {
                        picked.push(index);
                    }
                });
                ctx.request_repaint();
            }));
        let _ = button.add_event_listener_with_callback(
            "click",
            on_click.as_ref().unchecked_ref::<js_sys::Function>(),
        );
        // Listener lives as long as the button element.
        on_click.forget();
        let _ = menu.append_child(&button);
    }

    let _ = body.append_child(&menu);
}
