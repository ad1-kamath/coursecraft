//! DOM overlay for per-video control bars on the web player.
//!
//! On the web, `<video>` elements sit in the DOM above the eframe `<canvas>`
//! (`z-index: 10`), so an egui-painted control bar on the canvas would be
//! covered by a running video. Mirroring each visible [`VideoBarView`] as a
//! bounded `<div data-cc-video-bar="…">` at `z-index: 15` keeps the video
//! visible underneath while keeping the controls clickable and visually
//! identical to the desktop player and editor preview.
//!
//! All elements inside this overlay carry `aria-hidden="true"` and
//! `tabindex="-1"` so [`crate::a11y::AccessLayer`] remains the single ARIA DOM
//! mirror without double-announcing controls.

use coursecraft_render::VideoBarView;
#[cfg(target_arch = "wasm32")]
use coursecraft_render::VideoControlKind;

/// Z-index for the DOM per-video control bar: strictly above `<video>` (`10`)
/// and DOM captions (`11`), and strictly below the caption menu (`20`).
pub(crate) const VIDEO_CONTROLS_Z_INDEX: u32 = 15;

fn finite_or(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

/// Sanitized `(left, top, width, height)` in CSS pixels for `r`.
#[must_use]
pub(crate) fn sanitized_rect(r: egui::Rect) -> (f32, f32, f32, f32) {
    let left = finite_or(r.left(), 0.0).max(0.0);
    let top = finite_or(r.top(), 0.0).max(0.0);
    let width = finite_or(r.width(), 0.0).max(0.0);
    let height = finite_or(r.height(), 0.0).max(0.0);
    (left, top, width, height)
}

/// Inline CSS for one per-video control bar container (`position: fixed`).
#[must_use]
pub(crate) fn bar_container_css(view: &VideoBarView) -> String {
    let (left, top, width, height) = sanitized_rect(view.layout.bar_rect);
    let width = width.max(1.0);
    let height = height.max(1.0);
    let [r, g, b, a] = view.colors.bar.to_srgba_unmultiplied();
    let alpha = f32::from(a) / 255.0;
    let [tr, tg, tb, _] = view.colors.text.to_srgba_unmultiplied();
    format!(
        "position:fixed;left:{left:.1}px;top:{top:.1}px;width:{width:.1}px;height:{height:.1}px;\
         z-index:{VIDEO_CONTROLS_Z_INDEX};pointer-events:auto;box-sizing:border-box;\
         background:rgba({r},{g},{b},{alpha:.3});color:rgb({tr},{tg},{tb});\
         user-select:none;overflow:hidden;font-family:system-ui,-apple-system,'Segoe UI',sans-serif;"
    )
}

/// Seek progress percentage in `0.0..=100.0` for `view`, safe when
/// `duration_ms` is `None` or `0` or when `elapsed_ms` exceeds `duration_ms`.
#[must_use]
pub(crate) fn seek_fill_percent(view: &VideoBarView) -> f32 {
    let p = view.progress();
    if p.is_finite() {
        (p * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    }
}

/// Map a viewport `clientX` coordinate inside `seek_rect` to a file-time seek
/// position in milliseconds, clamped to `[trim_start_ms, trim_start_ms + duration_ms]`.
#[must_use]
pub(crate) fn seek_ms_from_client_x(
    client_x: f32,
    seek_rect: egui::Rect,
    trim_start_ms: u64,
    duration_ms: u64,
) -> u64 {
    if !client_x.is_finite() || !seek_rect.is_finite() {
        return trim_start_ms;
    }
    let w = seek_rect.width().max(1.0);
    let raw = (client_x - seek_rect.left()) / w;
    let frac = if raw.is_nan() {
        0.0
    } else {
        raw.clamp(0.0, 1.0) as f64
    };
    let offset = (frac * duration_ms as f64).round().max(0.0) as u64;
    trim_start_ms.saturating_add(offset.min(duration_ms))
}

#[cfg(target_arch = "wasm32")]
#[derive(PartialEq)]
struct RenderedBarSnapshot {
    object: String,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    playing: bool,
    muted: bool,
    elapsed_ms: u64,
    duration_ms: Option<u64>,
    time_text: String,
    focused_control: Option<VideoControlKind>,
    bar_color: [u8; 4],
    text_color: [u8; 4],
    accent_color: [u8; 4],
    scale_x100: i32,
}

#[cfg(target_arch = "wasm32")]
impl RenderedBarSnapshot {
    fn from_view(view: &VideoBarView) -> Self {
        let (left, top, width, height) = sanitized_rect(view.layout.bar_rect);
        Self {
            object: view.object.clone(),
            left: (left * 10.0).round() as i32,
            top: (top * 10.0).round() as i32,
            width: (width * 10.0).round() as i32,
            height: (height * 10.0).round() as i32,
            playing: view.playing,
            muted: view.muted,
            elapsed_ms: view.elapsed_ms,
            duration_ms: view.duration_ms,
            time_text: view.time_text.clone(),
            focused_control: view.focused_control,
            bar_color: view.colors.bar.to_srgba_unmultiplied(),
            text_color: view.colors.text.to_srgba_unmultiplied(),
            accent_color: view.colors.accent.to_srgba_unmultiplied(),
            scale_x100: (finite_or(view.scale, 1.0) * 100.0).round() as i32,
        }
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static PENDING_INPUTS: std::cell::RefCell<Vec<coursecraft_logic::Input>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static HOVERED_BAR: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
    static SHOWN: std::cell::RefCell<Vec<RenderedBarSnapshot>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Drain any `Input`s produced by pointer interaction with the DOM video bars.
#[cfg(target_arch = "wasm32")]
pub(crate) fn take_inputs() -> Vec<coursecraft_logic::Input> {
    PENDING_INPUTS.with(|q| {
        q.try_borrow_mut()
            .map(|mut v| std::mem::take(&mut *v))
            .unwrap_or_default()
    })
}

/// Object ID of the video whose DOM control bar currently has the pointer over it.
#[cfg(target_arch = "wasm32")]
pub(crate) fn hovered_object() -> Option<String> {
    HOVERED_BAR.with(|h| h.try_borrow().ok().and_then(|v| v.clone()))
}

/// Synchronize the DOM per-video control bar overlays with `bars` (or remove
/// all when `hide == true`). Cheap when nothing changed.
#[cfg(target_arch = "wasm32")]
pub(crate) fn sync(bars: &[VideoBarView], hide: bool, ctx: &egui::Context) {
    let wanted: Vec<RenderedBarSnapshot> = if hide {
        Vec::new()
    } else {
        bars.iter().map(RenderedBarSnapshot::from_view).collect()
    };

    if hide || bars.is_empty() {
        HOVERED_BAR.with(|h| {
            if let Ok(mut hovered) = h.try_borrow_mut() {
                *hovered = None;
            }
        });
    } else {
        HOVERED_BAR.with(|h| {
            if let Ok(mut hovered) = h.try_borrow_mut()
                && let Some(obj) = hovered.as_ref()
                && !bars.iter().any(|b| &b.object == obj)
            {
                *hovered = None;
            }
        });
    }

    let unchanged = SHOWN.with(|shown| shown.try_borrow().is_ok_and(|s| *s == wanted));
    if unchanged {
        return;
    }

    remove_all();
    if !hide {
        for view in bars {
            show_bar(view, ctx);
        }
    }
    SHOWN.with(|shown| {
        if let Ok(mut s) = shown.try_borrow_mut() {
            *s = wanted;
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn remove_all() {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Ok(nodes) = document.query_selector_all("[data-cc-video-bar]") else {
        return;
    };
    for idx in 0..nodes.length() {
        if let Some(node) = nodes.item(idx) {
            use eframe::wasm_bindgen::JsCast as _;
            if let Ok(el) = node.dyn_into::<web_sys::Element>() {
                el.remove();
            }
        }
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
    cb.forget();
}

#[cfg(target_arch = "wasm32")]
fn event_client_x(ev: &web_sys::Event) -> Option<f32> {
    use eframe::wasm_bindgen::JsValue;
    js_sys::Reflect::get(ev.as_ref(), &JsValue::from_str("clientX"))
        .ok()
        .and_then(|v| v.as_f64())
        .map(|x| x as f32)
        .filter(|x| x.is_finite())
}

#[cfg(target_arch = "wasm32")]
fn push_input(input: coursecraft_logic::Input, ctx: &egui::Context) {
    PENDING_INPUTS.with(|q| {
        if let Ok(mut v) = q.try_borrow_mut() {
            v.push(input);
        }
    });
    ctx.request_repaint();
}

#[cfg(target_arch = "wasm32")]
fn relative_rect_css(bar_rect: egui::Rect, child_rect: egui::Rect, extra: &str) -> String {
    let (bx, by, _, _) = sanitized_rect(bar_rect);
    let (cx, cy, cw, ch) = sanitized_rect(child_rect);
    let left = (cx - bx).max(0.0);
    let top = (cy - by).max(0.0);
    let width = cw.max(1.0);
    let height = ch.max(1.0);
    format!(
        "position:absolute;left:{left:.1}px;top:{top:.1}px;width:{width:.1}px;height:{height:.1}px;\
         box-sizing:border-box;{extra}"
    )
}

#[cfg(target_arch = "wasm32")]
fn focus_outline_css(focused: bool) -> &'static str {
    if focused {
        "outline:2px solid #4D9DFF;outline-offset:-2px;border-radius:4px;"
    } else {
        "outline:none;"
    }
}

#[cfg(target_arch = "wasm32")]
fn play_pause_svg(playing: bool, text: [u8; 4]) -> String {
    let [r, g, b, _] = text;
    if playing {
        format!(
            "<svg viewBox=\"0 0 16 16\" width=\"14\" height=\"14\" aria-hidden=\"true\" style=\"display:block;pointer-events:none;\">\
             <rect x=\"3\" y=\"2.5\" width=\"3.5\" height=\"11\" rx=\"0.8\" fill=\"rgb({r},{g},{b})\"/>\
             <rect x=\"9.5\" y=\"2.5\" width=\"3.5\" height=\"11\" rx=\"0.8\" fill=\"rgb({r},{g},{b})\"/>\
             </svg>"
        )
    } else {
        format!(
            "<svg viewBox=\"0 0 16 16\" width=\"14\" height=\"14\" aria-hidden=\"true\" style=\"display:block;pointer-events:none;\">\
             <polygon points=\"4,2.5 13.5,8 4,13.5\" fill=\"rgb({r},{g},{b})\"/>\
             </svg>"
        )
    }
}

#[cfg(target_arch = "wasm32")]
fn mute_svg(muted: bool, text: [u8; 4]) -> String {
    let [r, g, b, _] = text;
    if muted {
        format!(
            "<svg viewBox=\"0 0 16 16\" width=\"14\" height=\"14\" aria-hidden=\"true\" style=\"display:block;pointer-events:none;\">\
             <polygon points=\"2,6 5.5,6 9.5,2.5 9.5,13.5 5.5,10 2,10\" fill=\"rgb({r},{g},{b})\"/>\
             <line x1=\"11.5\" y1=\"5.5\" x2=\"14.5\" y2=\"10.5\" stroke=\"rgb({r},{g},{b})\" stroke-width=\"1.8\" stroke-linecap=\"round\"/>\
             <line x1=\"14.5\" y1=\"5.5\" x2=\"11.5\" y2=\"10.5\" stroke=\"rgb({r},{g},{b})\" stroke-width=\"1.8\" stroke-linecap=\"round\"/>\
             </svg>"
        )
    } else {
        format!(
            "<svg viewBox=\"0 0 16 16\" width=\"14\" height=\"14\" aria-hidden=\"true\" style=\"display:block;pointer-events:none;\">\
             <polygon points=\"2,6 5.5,6 9.5,2.5 9.5,13.5 5.5,10 2,10\" fill=\"rgb({r},{g},{b})\"/>\
             <path d=\"M11.5,5.2 Q13.8,8 11.5,10.8\" fill=\"none\" stroke=\"rgb({r},{g},{b})\" stroke-width=\"1.6\" stroke-linecap=\"round\"/>\
             </svg>"
        )
    }
}

#[cfg(target_arch = "wasm32")]
fn show_bar(view: &VideoBarView, ctx: &egui::Context) {
    use eframe::wasm_bindgen::{JsCast as _, closure::Closure};

    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Some(body) = document.body() else {
        return;
    };
    let Ok(bar) = document.create_element("div") else {
        return;
    };
    let _ = bar.set_attribute("data-cc-video-bar", &view.object);
    let _ = bar.set_attribute("aria-hidden", "true");
    let _ = bar.set_attribute("style", &bar_container_css(view));
    stop_propagation_listener(&bar, "pointerdown");
    stop_propagation_listener(&bar, "mousedown");

    // Keep OnHover bars visible while the pointer moves over the DOM bar.
    {
        let obj = view.object.clone();
        let ctx = ctx.clone();
        let on_enter =
            Closure::<dyn FnMut(web_sys::Event)>::wrap(Box::new(move |_ev: web_sys::Event| {
                HOVERED_BAR.with(|h| {
                    if let Ok(mut hovered) = h.try_borrow_mut() {
                        *hovered = Some(obj.clone());
                    }
                });
                ctx.request_repaint();
            }));
        let _ = bar.add_event_listener_with_callback(
            "mouseenter",
            on_enter.as_ref().unchecked_ref::<js_sys::Function>(),
        );
        on_enter.forget();
    }
    {
        let obj = view.object.clone();
        let ctx = ctx.clone();
        let on_leave =
            Closure::<dyn FnMut(web_sys::Event)>::wrap(Box::new(move |_ev: web_sys::Event| {
                HOVERED_BAR.with(|h| {
                    if let Ok(mut hovered) = h.try_borrow_mut()
                        && hovered.as_deref() == Some(obj.as_str())
                    {
                        *hovered = None;
                    }
                });
                ctx.request_repaint();
            }));
        let _ = bar.add_event_listener_with_callback(
            "mouseleave",
            on_leave.as_ref().unchecked_ref::<js_sys::Function>(),
        );
        on_leave.forget();
    }

    let text_rgba = view.colors.text.to_srgba_unmultiplied();
    let accent_rgba = view.colors.accent.to_srgba_unmultiplied();

    // 1. Play / Pause button
    if let Ok(play_btn) = document.create_element("button") {
        let focused = view.focused_control == Some(VideoControlKind::PlayPause);
        let style = relative_rect_css(
            view.layout.bar_rect,
            view.layout.play_rect,
            &format!(
                "border:0;background:transparent;padding:0;margin:0;cursor:pointer;\
                 display:flex;align-items:center;justify-content:center;{}",
                focus_outline_css(focused)
            ),
        );
        let _ = play_btn.set_attribute("type", "button");
        let _ = play_btn.set_attribute("tabindex", "-1");
        let _ = play_btn.set_attribute("aria-hidden", "true");
        let _ = play_btn.set_attribute("style", &style);
        play_btn.set_inner_html(&play_pause_svg(view.playing, text_rgba));
        stop_propagation_listener(&play_btn, "pointerdown");
        stop_propagation_listener(&play_btn, "mousedown");

        let obj = view.object.clone();
        let ctx = ctx.clone();
        let on_click =
            Closure::<dyn FnMut(web_sys::Event)>::wrap(Box::new(move |ev: web_sys::Event| {
                ev.stop_propagation();
                push_input(
                    coursecraft_logic::Input::VideoPlayPause {
                        object: obj.clone(),
                    },
                    &ctx,
                );
            }));
        let _ = play_btn.add_event_listener_with_callback(
            "click",
            on_click.as_ref().unchecked_ref::<js_sys::Function>(),
        );
        on_click.forget();
        let _ = bar.append_child(&play_btn);
    }

    // 2. Seek track + accent fill + thumb
    if let Some(seek_rect) = view.layout.seek_rect
        && let Ok(seek_wrap) = document.create_element("div")
    {
        let focused = view.focused_control == Some(VideoControlKind::Seek);
        let style = relative_rect_css(
            view.layout.bar_rect,
            seek_rect,
            &format!(
                "cursor:pointer;display:flex;align-items:center;{}",
                focus_outline_css(focused)
            ),
        );
        let _ = seek_wrap.set_attribute("tabindex", "-1");
        let _ = seek_wrap.set_attribute("aria-hidden", "true");
        let _ = seek_wrap.set_attribute("style", &style);
        stop_propagation_listener(&seek_wrap, "mousedown");

        let pct = seek_fill_percent(view);
        let [tr, tg, tb, _] = text_rgba;
        let [ar, ag, ab, _] = accent_rgba;
        let track_h = (4.0 * view.scale.clamp(0.6, 2.0)).clamp(3.0, 7.0);
        let thumb_d = (10.0 * view.scale.clamp(0.6, 2.0)).clamp(7.0, 14.0);
        seek_wrap.set_inner_html(&format!(
            "<div style=\"position:relative;width:100%;height:{track_h:.1}px;border-radius:999px;\
             background:rgba({tr},{tg},{tb},0.28);pointer-events:none;\">\
             <div style=\"position:absolute;left:0;top:0;bottom:0;width:{pct:.2}%;border-radius:999px;\
             background:rgb({ar},{ag},{ab});\"></div>\
             <div style=\"position:absolute;top:50%;left:{pct:.2}%;width:{thumb_d:.1}px;height:{thumb_d:.1}px;\
             transform:translate(-50%,-50%);border-radius:50%;background:rgb({ar},{ag},{ab});\"></div>\
             </div>"
        ));

        let obj = view.object.clone();
        let trim_start_ms = view.trim_start_ms;
        let clip_dur_ms = view.duration_ms;
        let file_dur_ms = view
            .clip_end_ms
            .or_else(|| clip_dur_ms.map(|d| trim_start_ms.saturating_add(d)));
        let ctx = ctx.clone();
        let on_seek =
            Closure::<dyn FnMut(web_sys::Event)>::wrap(Box::new(move |ev: web_sys::Event| {
                ev.stop_propagation();
                let Some(dur) = clip_dur_ms else {
                    return;
                };
                if let Some(client_x) = event_client_x(&ev) {
                    let ms = seek_ms_from_client_x(client_x, seek_rect, trim_start_ms, dur);
                    push_input(
                        coursecraft_logic::Input::VideoSeek {
                            object: obj.clone(),
                            ms,
                            duration_ms: file_dur_ms,
                        },
                        &ctx,
                    );
                }
            }));
        let _ = seek_wrap.add_event_listener_with_callback(
            "pointerdown",
            on_seek.as_ref().unchecked_ref::<js_sys::Function>(),
        );
        on_seek.forget();
        let _ = bar.append_child(&seek_wrap);
    }

    // 3. Elapsed / total time text
    if let Some(time_rect) = view.layout.time_rect
        && let Ok(time_el) = document.create_element("div")
    {
        let [tr, tg, tb, _] = text_rgba;
        let font_px = (11.0 * view.scale.clamp(0.75, 1.5)).clamp(9.0, 15.0);
        let style = relative_rect_css(
            view.layout.bar_rect,
            time_rect,
            &format!(
                "display:flex;align-items:center;justify-content:center;\
                 font-size:{font_px:.1}px;font-variant-numeric:tabular-nums;\
                 color:rgb({tr},{tg},{tb});white-space:nowrap;pointer-events:none;"
            ),
        );
        let _ = time_el.set_attribute("tabindex", "-1");
        let _ = time_el.set_attribute("aria-hidden", "true");
        let _ = time_el.set_attribute("style", &style);
        time_el.set_text_content(Some(&view.time_text));
        let _ = bar.append_child(&time_el);
    }

    // 4. Mute / Unmute button
    if let Some(mute_rect) = view.layout.mute_rect
        && let Ok(mute_btn) = document.create_element("button")
    {
        let focused = view.focused_control == Some(VideoControlKind::Mute);
        let style = relative_rect_css(
            view.layout.bar_rect,
            mute_rect,
            &format!(
                "border:0;background:transparent;padding:0;margin:0;cursor:pointer;\
                 display:flex;align-items:center;justify-content:center;{}",
                focus_outline_css(focused)
            ),
        );
        let _ = mute_btn.set_attribute("type", "button");
        let _ = mute_btn.set_attribute("tabindex", "-1");
        let _ = mute_btn.set_attribute("aria-hidden", "true");
        let _ = mute_btn.set_attribute("style", &style);
        mute_btn.set_inner_html(&mute_svg(view.muted, text_rgba));
        stop_propagation_listener(&mute_btn, "pointerdown");
        stop_propagation_listener(&mute_btn, "mousedown");

        let obj = view.object.clone();
        let ctx = ctx.clone();
        let on_click =
            Closure::<dyn FnMut(web_sys::Event)>::wrap(Box::new(move |ev: web_sys::Event| {
                ev.stop_propagation();
                push_input(
                    coursecraft_logic::Input::VideoToggleMute {
                        object: obj.clone(),
                    },
                    &ctx,
                );
            }));
        let _ = mute_btn.add_event_listener_with_callback(
            "click",
            on_click.as_ref().unchecked_ref::<js_sys::Function>(),
        );
        on_click.forget();
        let _ = bar.append_child(&mute_btn);
    }

    let _ = body.append_child(&bar);
}
