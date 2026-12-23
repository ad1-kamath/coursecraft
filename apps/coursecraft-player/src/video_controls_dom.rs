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
#[cfg(test)]
#[must_use]
pub(crate) fn bar_container_css(view: &VideoBarView) -> String {
    bar_container_css_with_clip(view, &coursecraft_playback::OverlayClip::Full)
}

/// Inline CSS for one per-video control bar container with an optional overlay clip.
#[must_use]
pub(crate) fn bar_container_css_with_clip(
    view: &VideoBarView,
    clip: &coursecraft_playback::OverlayClip,
) -> String {
    if matches!(clip, coursecraft_playback::OverlayClip::Hidden) {
        return "display:none;".to_owned();
    }
    let (left, top, width, height) = sanitized_rect(view.layout.bar_rect);
    let width = width.max(1.0);
    let height = height.max(1.0);
    let [r, g, b, a] = view.colors.bar.to_srgba_unmultiplied();
    let alpha = f32::from(a) / 255.0;
    let [tr, tg, tb, _] = view.colors.text.to_srgba_unmultiplied();
    let mut css = format!(
        "position:fixed;left:{left:.1}px;top:{top:.1}px;width:{width:.1}px;height:{height:.1}px;\
         z-index:{VIDEO_CONTROLS_Z_INDEX};pointer-events:auto;box-sizing:border-box;\
         background:rgba({r},{g},{b},{alpha:.3});color:rgb({tr},{tg},{tb});\
         user-select:none;overflow:hidden;font-family:system-ui,-apple-system,'Segoe UI',sans-serif;"
    );
    if let coursecraft_playback::OverlayClip::Cutout(path) = clip {
        css.push_str(&format!("clip-path:{path};-webkit-clip-path:{path};"));
    }
    css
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
#[cfg(test)]
#[must_use]
pub(crate) fn seek_ms_from_client_x(
    client_x: f32,
    seek_rect: egui::Rect,
    trim_start_ms: u64,
    duration_ms: u64,
) -> u64 {
    seek_ms_from_client_x_rtl(client_x, seek_rect, trim_start_ms, duration_ms, false)
}

/// Like [`seek_ms_from_client_x`], mirrored for a right-to-left course: the
/// right edge of the track is the start.
#[cfg(test)]
#[must_use]
pub(crate) fn seek_ms_from_client_x_rtl(
    client_x: f32,
    seek_rect: egui::Rect,
    trim_start_ms: u64,
    duration_ms: u64,
    rtl: bool,
) -> u64 {
    if !client_x.is_finite() || !seek_rect.is_finite() || seek_rect.width() <= 0.0 {
        return trim_start_ms;
    }
    let raw = if rtl {
        (seek_rect.right() - client_x) / seek_rect.width()
    } else {
        (client_x - seek_rect.left()) / seek_rect.width()
    };
    let frac = if raw.is_nan() {
        0.0
    } else {
        raw.clamp(0.0, 1.0) as f64
    };
    let offset = (frac * duration_ms as f64).round().max(0.0) as u64;
    trim_start_ms.saturating_add(offset.min(duration_ms))
}

/// Map a viewport `clientX` inside `seek_rect` to the file-time seek the
/// runtime expects: the fraction along the track is clip time (a drag
/// crosses a join smoothly), converted through `map`.
#[cfg(any(target_arch = "wasm32", test))]
#[must_use]
pub(crate) fn seek_file_ms_from_client_x_rtl(
    client_x: f32,
    seek_rect: egui::Rect,
    map: &coursecraft_course::ClipMap,
    rtl: bool,
) -> u64 {
    let Some(duration_ms) = map.clip_length_ms() else {
        return map.effective_start_ms();
    };
    if !client_x.is_finite() || !seek_rect.is_finite() || seek_rect.width() <= 0.0 {
        return map.effective_start_ms();
    }
    let raw = if rtl {
        (seek_rect.right() - client_x) / seek_rect.width()
    } else {
        (client_x - seek_rect.left()) / seek_rect.width()
    };
    let frac = if raw.is_nan() {
        0.0
    } else {
        raw.clamp(0.0, 1.0) as f64
    };
    let offset = (frac * duration_ms as f64).round().max(0.0) as u64;
    let clip_ms = offset.min(duration_ms);
    map.clip_to_file_ms(clip_ms)
        .or_else(|| map.effective_end_ms())
        .unwrap_or_else(|| map.effective_start_ms())
}

/// Sanitized scale factor for DOM bar sizing (`NaN` / non-finite falls back to `1.0`).
#[must_use]
fn sanitized_scale(scale: f32) -> f32 {
    finite_or(scale, 1.0)
}

/// `(track_height_px, thumb_diameter_px)` for the DOM seek track, safe for hostile scales.
#[must_use]
pub(crate) fn seek_metrics_px(scale: f32) -> (f32, f32) {
    let s = sanitized_scale(scale).clamp(0.6, 2.0);
    let track_h = (4.0 * s).clamp(3.0, 7.0);
    let thumb_d = (10.0 * s).clamp(7.0, 14.0);
    (track_h, thumb_d)
}

/// Font size in CSS pixels for the DOM time label, safe for hostile scales.
#[must_use]
pub(crate) fn time_font_px(scale: f32) -> f32 {
    let s = sanitized_scale(scale).clamp(0.75, 1.5);
    (11.0 * s).clamp(9.0, 15.0)
}

/// Inline CSS positioning a child control relative to `bar_rect`.
#[must_use]
pub(crate) fn relative_rect_css(
    bar_rect: egui::Rect,
    child_rect: egui::Rect,
    extra: &str,
) -> String {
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

/// Inline CSS for the seek track background bar.
#[must_use]
pub(crate) fn seek_track_css(scale: f32, text_rgba: [u8; 4]) -> String {
    let (track_h, _) = seek_metrics_px(scale);
    let [tr, tg, tb, _] = text_rgba;
    format!(
        "position:relative;width:100%;height:{track_h:.1}px;border-radius:999px;\
         background:rgba({tr},{tg},{tb},0.28);pointer-events:none;"
    )
}

/// Inline CSS for the seek track accent progress fill.
#[cfg(test)]
#[must_use]
pub(crate) fn seek_fill_css(pct: f32, accent_rgba: [u8; 4]) -> String {
    seek_fill_css_rtl(pct, accent_rgba, false)
}

/// Like [`seek_fill_css`], anchored to the right edge for a right-to-left course.
#[must_use]
pub(crate) fn seek_fill_css_rtl(pct: f32, accent_rgba: [u8; 4], rtl: bool) -> String {
    let pct = finite_or(pct, 0.0).clamp(0.0, 100.0);
    let [ar, ag, ab, _] = accent_rgba;
    let anchor = if rtl { "right:0" } else { "left:0" };
    format!(
        "position:absolute;{anchor};top:0;bottom:0;width:{pct:.2}%;border-radius:999px;\
         background:rgb({ar},{ag},{ab});"
    )
}

/// Inline CSS for the seek thumb dot.
#[cfg(test)]
#[must_use]
pub(crate) fn seek_thumb_css(pct: f32, scale: f32, accent_rgba: [u8; 4]) -> String {
    seek_thumb_css_rtl(pct, scale, accent_rgba, false)
}

/// Like [`seek_thumb_css`], mirrored for a right-to-left course.
#[must_use]
pub(crate) fn seek_thumb_css_rtl(pct: f32, scale: f32, accent_rgba: [u8; 4], rtl: bool) -> String {
    let pct = finite_or(pct, 0.0).clamp(0.0, 100.0);
    let pct = if rtl { 100.0 - pct } else { pct };
    let (_, thumb_d) = seek_metrics_px(scale);
    let [ar, ag, ab, _] = accent_rgba;
    format!(
        "position:absolute;top:50%;left:{pct:.2}%;width:{thumb_d:.1}px;height:{thumb_d:.1}px;\
         transform:translate(-50%,-50%);border-radius:50%;background:rgb({ar},{ag},{ab});"
    )
}

/// Inline CSS for the elapsed/total time label inside the bar.
#[must_use]
pub(crate) fn time_label_css(
    bar_rect: egui::Rect,
    time_rect: egui::Rect,
    scale: f32,
    text_rgba: [u8; 4],
) -> String {
    let [tr, tg, tb, _] = text_rgba;
    let font_px = time_font_px(scale);
    relative_rect_css(
        bar_rect,
        time_rect,
        &format!(
            "display:flex;align-items:center;justify-content:center;\
             font-size:{font_px:.1}px;font-variant-numeric:tabular-nums;\
             color:rgb({tr},{tg},{tb});white-space:nowrap;pointer-events:none;"
        ),
    )
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone, PartialEq)]
struct BarSeekState {
    seek_rect: Option<egui::Rect>,
    clip_map: coursecraft_course::ClipMap,
    duration_ms: Option<u64>,
    file_dur_ms: Option<u64>,
    rtl: bool,
}

#[cfg(target_arch = "wasm32")]
impl BarSeekState {
    fn from_view(view: &VideoBarView) -> Self {
        Self {
            seek_rect: view.layout.seek_rect,
            clip_map: view.clip_map.clone(),
            duration_ms: view.duration_ms,
            file_dur_ms: view.clip_end_ms,
            rtl: view.layout.rtl,
        }
    }
}

#[cfg(target_arch = "wasm32")]
struct DomListener {
    target: web_sys::EventTarget,
    event_name: &'static str,
    closure: eframe::wasm_bindgen::closure::Closure<dyn FnMut(web_sys::Event)>,
}

#[cfg(target_arch = "wasm32")]
impl Drop for DomListener {
    fn drop(&mut self) {
        use eframe::wasm_bindgen::JsCast as _;
        let _ = self.target.remove_event_listener_with_callback(
            self.event_name,
            self.closure.as_ref().unchecked_ref::<js_sys::Function>(),
        );
    }
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone)]
struct ActiveDrag {
    object: String,
    seek_state: std::rc::Rc<std::cell::RefCell<BarSeekState>>,
    ctx: egui::Context,
}

#[cfg(target_arch = "wasm32")]
struct MountedBar {
    root: web_sys::Element,
    play_btn: web_sys::Element,
    seek_wrap: web_sys::Element,
    seek_track: web_sys::Element,
    seek_fill: web_sys::Element,
    seek_thumb: web_sys::Element,
    time_el: web_sys::Element,
    mute_btn: web_sys::Element,
    seek_state: std::rc::Rc<std::cell::RefCell<BarSeekState>>,
    listeners: Vec<DomListener>,
    root_style: String,
    play_style: String,
    play_svg_key: Option<(bool, [u8; 4])>,
    seek_wrap_style: String,
    seek_track_style: String,
    seek_fill_style: String,
    seek_thumb_style: String,
    time_style: String,
    time_text: Option<String>,
    mute_style: String,
    mute_svg_key: Option<(bool, [u8; 4])>,
}

#[cfg(target_arch = "wasm32")]
impl Drop for MountedBar {
    fn drop(&mut self) {
        self.listeners.clear();
        self.root.remove();
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static PENDING_INPUTS: std::cell::RefCell<Vec<coursecraft_logic::Input>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static HOVERED_BAR: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
    static ACTIVE_DRAG: std::cell::RefCell<Option<ActiveDrag>> =
        const { std::cell::RefCell::new(None) };
    static MOUNTED_BARS: std::cell::RefCell<std::collections::BTreeMap<String, MountedBar>> =
        const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
    static WINDOW_DRAG_LISTENERS: std::cell::RefCell<Vec<DomListener>> =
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

/// Object ID of the video whose DOM control bar currently has the pointer over it
/// (or is being seek-dragged, so `OnHover` bars stay visible during a drag).
#[cfg(target_arch = "wasm32")]
pub(crate) fn hovered_object() -> Option<String> {
    let dragged = ACTIVE_DRAG.with(|d| {
        d.try_borrow()
            .ok()
            .and_then(|v| v.as_ref().map(|drag| drag.object.clone()))
    });
    dragged.or_else(|| HOVERED_BAR.with(|h| h.try_borrow().ok().and_then(|v| v.clone())))
}

/// Synchronize the DOM per-video control bar overlays with `bars` (or remove
/// all when `hide == true`). Updates mounted bars in place so clicks and hover
/// are never dropped during playback.
#[cfg(target_arch = "wasm32")]
pub(crate) fn sync(
    bars: &[VideoBarView],
    hide: bool,
    mut fill_cutouts: impl FnMut(&str, &mut Vec<[f32; 4]>),
    ctx: &egui::Context,
) {
    if hide {
        clear_hover_and_drag();
        MOUNTED_BARS.with(|m| {
            if let Ok(mut map) = m.try_borrow_mut() {
                map.clear();
            }
        });
        return;
    }

    prune_hover_and_drag(bars);
    let supports_clip = coursecraft_playback::overlay_clip::browser_supports_clip_path_evenodd();
    let mut cutouts = Vec::new();
    MOUNTED_BARS.with(|m| {
        let Ok(mut map) = m.try_borrow_mut() else {
            return;
        };
        map.retain(|obj, _| bars.iter().any(|b| &b.object == obj));
        for view in bars {
            cutouts.clear();
            fill_cutouts(&view.object, &mut cutouts);
            let clip = if cutouts.is_empty() {
                coursecraft_playback::OverlayClip::Full
            } else {
                let (left, top, width, height) = sanitized_rect(view.layout.bar_rect);
                coursecraft_playback::overlay_clip::compute_overlay_clip(
                    [left, top, width.max(1.0), height.max(1.0)],
                    None,
                    &cutouts,
                    supports_clip,
                )
            };
            if let Some(mounted) = map.get_mut(&view.object) {
                mounted.update(view, &clip);
            } else if let Some(mounted) = MountedBar::mount(view, &clip, ctx) {
                map.insert(view.object.clone(), mounted);
            }
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn clear_hover_and_drag() {
    HOVERED_BAR.with(|h| {
        if let Ok(mut hovered) = h.try_borrow_mut() {
            *hovered = None;
        }
    });
    ACTIVE_DRAG.with(|d| {
        if let Ok(mut active) = d.try_borrow_mut() {
            *active = None;
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn prune_hover_and_drag(bars: &[VideoBarView]) {
    HOVERED_BAR.with(|h| {
        if let Ok(mut hovered) = h.try_borrow_mut()
            && let Some(obj) = hovered.as_ref()
            && !bars.iter().any(|b| &b.object == obj)
        {
            *hovered = None;
        }
    });
    ACTIVE_DRAG.with(|d| {
        if let Ok(mut active) = d.try_borrow_mut()
            && let Some(drag) = active.as_ref()
            && !bars
                .iter()
                .any(|b| b.object == drag.object && b.layout.seek_rect.is_some())
        {
            *active = None;
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn attach_listener<F>(
    target: &web_sys::EventTarget,
    event_name: &'static str,
    handler: F,
) -> DomListener
where
    F: FnMut(web_sys::Event) + 'static,
{
    use eframe::wasm_bindgen::{JsCast as _, closure::Closure};

    let closure = Closure::<dyn FnMut(web_sys::Event)>::wrap(Box::new(handler));
    let _ = target.add_event_listener_with_callback(
        event_name,
        closure.as_ref().unchecked_ref::<js_sys::Function>(),
    );
    DomListener {
        target: target.clone(),
        event_name,
        closure,
    }
}

#[cfg(target_arch = "wasm32")]
fn attach_stop_propagation(element: &web_sys::Element, event_name: &'static str) -> DomListener {
    let target: web_sys::EventTarget = element.clone().into();
    attach_listener(&target, event_name, |ev| {
        ev.stop_propagation();
    })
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
fn event_button(ev: &web_sys::Event) -> Option<i32> {
    use eframe::wasm_bindgen::JsValue;
    js_sys::Reflect::get(ev.as_ref(), &JsValue::from_str("button"))
        .ok()
        .and_then(|v| v.as_f64())
        .filter(|b| b.is_finite())
        .map(|b| b as i32)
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
fn emit_seek_from_state(
    object: &str,
    seek_state: &std::rc::Rc<std::cell::RefCell<BarSeekState>>,
    client_x: f32,
    ctx: &egui::Context,
) -> bool {
    let Ok(state) = seek_state.try_borrow() else {
        return false;
    };
    let (Some(seek_rect), Some(_dur)) = (state.seek_rect, state.duration_ms) else {
        return false;
    };
    let ms = seek_file_ms_from_client_x_rtl(client_x, seek_rect, &state.clip_map, state.rtl);
    let file_dur_ms = state.file_dur_ms;
    drop(state);
    push_input(
        coursecraft_logic::Input::VideoSeek {
            object: object.to_owned(),
            ms,
            duration_ms: file_dur_ms,
        },
        ctx,
    );
    true
}

#[cfg(target_arch = "wasm32")]
fn ensure_window_drag_listeners() {
    WINDOW_DRAG_LISTENERS.with(|cell| {
        let Ok(mut listeners) = cell.try_borrow_mut() else {
            return;
        };
        if !listeners.is_empty() {
            return;
        }
        let Some(window) = web_sys::window() else {
            return;
        };
        let target: web_sys::EventTarget = window.into();

        let on_move = attach_listener(&target, "pointermove", |ev| {
            let drag = ACTIVE_DRAG.with(|d| d.try_borrow().ok().and_then(|v| v.clone()));
            if let Some(drag) = drag
                && let Some(client_x) = event_client_x(&ev)
            {
                let _ = emit_seek_from_state(&drag.object, &drag.seek_state, client_x, &drag.ctx);
            }
        });
        let on_up = attach_listener(&target, "pointerup", |_ev| {
            finish_active_drag();
        });
        let on_cancel = attach_listener(&target, "pointercancel", |_ev| {
            finish_active_drag();
        });
        listeners.push(on_move);
        listeners.push(on_up);
        listeners.push(on_cancel);
    });
}

#[cfg(target_arch = "wasm32")]
fn finish_active_drag() {
    let prev = ACTIVE_DRAG.with(|d| d.try_borrow_mut().ok().and_then(|mut v| v.take()));
    if let Some(drag) = prev {
        drag.ctx.request_repaint();
    }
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
fn update_style_if_changed(element: &web_sys::Element, cached: &mut String, next: String) {
    if *cached != next {
        let _ = element.set_attribute("style", &next);
        *cached = next;
    }
}

#[cfg(target_arch = "wasm32")]
fn mount_root(
    document: &web_sys::Document,
    object: &str,
    ctx: &egui::Context,
    listeners: &mut Vec<DomListener>,
) -> Option<web_sys::Element> {
    let bar = document.create_element("div").ok()?;
    let _ = bar.set_attribute("data-cc-video-bar", object);
    let _ = bar.set_attribute("aria-hidden", "true");
    listeners.push(attach_stop_propagation(&bar, "pointerdown"));
    listeners.push(attach_stop_propagation(&bar, "mousedown"));

    let bar_target: web_sys::EventTarget = bar.clone().into();
    let enter_obj = object.to_owned();
    let enter_ctx = ctx.clone();
    listeners.push(attach_listener(&bar_target, "mouseenter", move |_ev| {
        HOVERED_BAR.with(|h| {
            if let Ok(mut hovered) = h.try_borrow_mut() {
                *hovered = Some(enter_obj.clone());
            }
        });
        enter_ctx.request_repaint();
    }));

    let leave_obj = object.to_owned();
    let leave_ctx = ctx.clone();
    listeners.push(attach_listener(&bar_target, "mouseleave", move |_ev| {
        HOVERED_BAR.with(|h| {
            if let Ok(mut hovered) = h.try_borrow_mut()
                && hovered.as_deref() == Some(leave_obj.as_str())
            {
                *hovered = None;
            }
        });
        leave_ctx.request_repaint();
    }));

    Some(bar)
}

#[cfg(target_arch = "wasm32")]
fn mount_action_button(
    document: &web_sys::Document,
    object: &str,
    ctx: &egui::Context,
    listeners: &mut Vec<DomListener>,
    make_input: fn(String) -> coursecraft_logic::Input,
) -> Option<web_sys::Element> {
    let btn = document.create_element("button").ok()?;
    let _ = btn.set_attribute("type", "button");
    let _ = btn.set_attribute("tabindex", "-1");
    let _ = btn.set_attribute("aria-hidden", "true");
    listeners.push(attach_stop_propagation(&btn, "pointerdown"));
    listeners.push(attach_stop_propagation(&btn, "mousedown"));

    let target: web_sys::EventTarget = btn.clone().into();
    let obj = object.to_owned();
    let ctx = ctx.clone();
    listeners.push(attach_listener(&target, "click", move |ev| {
        ev.stop_propagation();
        push_input(make_input(obj.clone()), &ctx);
    }));
    Some(btn)
}

#[cfg(target_arch = "wasm32")]
fn mount_seek_elements(
    document: &web_sys::Document,
    object: &str,
    seek_state: &std::rc::Rc<std::cell::RefCell<BarSeekState>>,
    ctx: &egui::Context,
    listeners: &mut Vec<DomListener>,
) -> Option<(
    web_sys::Element,
    web_sys::Element,
    web_sys::Element,
    web_sys::Element,
)> {
    let seek_wrap = document.create_element("div").ok()?;
    let _ = seek_wrap.set_attribute("tabindex", "-1");
    let _ = seek_wrap.set_attribute("aria-hidden", "true");
    let seek_track = document.create_element("div").ok()?;
    let seek_fill = document.create_element("div").ok()?;
    let seek_thumb = document.create_element("div").ok()?;
    let _ = seek_track.append_child(&seek_fill);
    let _ = seek_track.append_child(&seek_thumb);
    let _ = seek_wrap.append_child(&seek_track);

    listeners.push(attach_stop_propagation(&seek_wrap, "mousedown"));
    let target: web_sys::EventTarget = seek_wrap.clone().into();
    let obj = object.to_owned();
    let state_ref = std::rc::Rc::clone(seek_state);
    let ctx = ctx.clone();
    listeners.push(attach_listener(&target, "pointerdown", move |ev| {
        ev.stop_propagation();
        if event_button(&ev).is_some_and(|b| b != 0) {
            return;
        }
        let Some(client_x) = event_client_x(&ev) else {
            return;
        };
        if emit_seek_from_state(&obj, &state_ref, client_x, &ctx) {
            ev.prevent_default();
            ensure_window_drag_listeners();
            ACTIVE_DRAG.with(|d| {
                if let Ok(mut active) = d.try_borrow_mut() {
                    *active = Some(ActiveDrag {
                        object: obj.clone(),
                        seek_state: std::rc::Rc::clone(&state_ref),
                        ctx: ctx.clone(),
                    });
                }
            });
        }
    }));

    Some((seek_wrap, seek_track, seek_fill, seek_thumb))
}

#[cfg(target_arch = "wasm32")]
impl MountedBar {
    fn mount(
        view: &VideoBarView,
        clip: &coursecraft_playback::OverlayClip,
        ctx: &egui::Context,
    ) -> Option<Self> {
        let document = web_sys::window()?.document()?;
        let body = document.body()?;
        let mut listeners = Vec::new();

        let root = mount_root(&document, &view.object, ctx, &mut listeners)?;
        let play_btn =
            mount_action_button(&document, &view.object, ctx, &mut listeners, |object| {
                coursecraft_logic::Input::VideoPlayPause { object }
            })?;
        let seek_state = std::rc::Rc::new(std::cell::RefCell::new(BarSeekState::from_view(view)));
        let (seek_wrap, seek_track, seek_fill, seek_thumb) =
            mount_seek_elements(&document, &view.object, &seek_state, ctx, &mut listeners)?;

        let time_el = document.create_element("div").ok()?;
        let _ = time_el.set_attribute("tabindex", "-1");
        let _ = time_el.set_attribute("aria-hidden", "true");

        let mute_btn =
            mount_action_button(&document, &view.object, ctx, &mut listeners, |object| {
                coursecraft_logic::Input::VideoToggleMute { object }
            })?;

        let _ = root.append_child(&play_btn);
        let _ = root.append_child(&seek_wrap);
        let _ = root.append_child(&time_el);
        let _ = root.append_child(&mute_btn);

        let mut mounted = Self {
            root,
            play_btn,
            seek_wrap,
            seek_track,
            seek_fill,
            seek_thumb,
            time_el,
            mute_btn,
            seek_state,
            listeners,
            root_style: String::new(),
            play_style: String::new(),
            play_svg_key: None,
            seek_wrap_style: String::new(),
            seek_track_style: String::new(),
            seek_fill_style: String::new(),
            seek_thumb_style: String::new(),
            time_style: String::new(),
            time_text: None,
            mute_style: String::new(),
            mute_svg_key: None,
        };
        mounted.update(view, clip);
        let _ = body.append_child(&mounted.root);
        Some(mounted)
    }

    fn update(&mut self, view: &VideoBarView, clip: &coursecraft_playback::OverlayClip) {
        if let Ok(mut state) = self.seek_state.try_borrow_mut() {
            *state = BarSeekState::from_view(view);
        }

        let text_rgba = view.colors.text.to_srgba_unmultiplied();
        let accent_rgba = view.colors.accent.to_srgba_unmultiplied();

        update_style_if_changed(
            &self.root,
            &mut self.root_style,
            bar_container_css_with_clip(view, clip),
        );

        let play_focused = view.focused_control == Some(VideoControlKind::PlayPause);
        let next_play_style = relative_rect_css(
            view.layout.bar_rect,
            view.layout.play_rect,
            &format!(
                "border:0;background:transparent;padding:0;margin:0;cursor:pointer;\
                 display:flex;align-items:center;justify-content:center;{}",
                focus_outline_css(play_focused)
            ),
        );
        update_style_if_changed(&self.play_btn, &mut self.play_style, next_play_style);
        let play_key = (view.playing, text_rgba);
        if self.play_svg_key != Some(play_key) {
            self.play_btn
                .set_inner_html(&play_pause_svg(view.playing, text_rgba));
            self.play_svg_key = Some(play_key);
        }

        self.update_seek(view, text_rgba, accent_rgba);
        self.update_time(view, text_rgba);
        self.update_mute(view, text_rgba);
    }

    fn update_seek(&mut self, view: &VideoBarView, text_rgba: [u8; 4], accent_rgba: [u8; 4]) {
        let Some(seek_rect) = view.layout.seek_rect else {
            update_style_if_changed(
                &self.seek_wrap,
                &mut self.seek_wrap_style,
                "display:none;".to_owned(),
            );
            return;
        };
        let focused = view.focused_control == Some(VideoControlKind::Seek);
        let wrap_style = relative_rect_css(
            view.layout.bar_rect,
            seek_rect,
            &format!(
                "cursor:pointer;display:flex;align-items:center;{}",
                focus_outline_css(focused)
            ),
        );
        update_style_if_changed(&self.seek_wrap, &mut self.seek_wrap_style, wrap_style);

        let pct = seek_fill_percent(view);
        update_style_if_changed(
            &self.seek_track,
            &mut self.seek_track_style,
            seek_track_css(view.scale, text_rgba),
        );
        update_style_if_changed(
            &self.seek_fill,
            &mut self.seek_fill_style,
            seek_fill_css_rtl(pct, accent_rgba, view.layout.rtl),
        );
        update_style_if_changed(
            &self.seek_thumb,
            &mut self.seek_thumb_style,
            seek_thumb_css_rtl(pct, view.scale, accent_rgba, view.layout.rtl),
        );
    }

    fn update_time(&mut self, view: &VideoBarView, text_rgba: [u8; 4]) {
        let Some(time_rect) = view.layout.time_rect else {
            update_style_if_changed(
                &self.time_el,
                &mut self.time_style,
                "display:none;".to_owned(),
            );
            return;
        };
        let next_style = time_label_css(view.layout.bar_rect, time_rect, view.scale, text_rgba);
        update_style_if_changed(&self.time_el, &mut self.time_style, next_style);
        if self.time_text.as_deref() != Some(view.time_text.as_str()) {
            self.time_el.set_text_content(Some(&view.time_text));
            self.time_text = Some(view.time_text.clone());
        }
    }

    fn update_mute(&mut self, view: &VideoBarView, text_rgba: [u8; 4]) {
        let Some(mute_rect) = view.layout.mute_rect else {
            update_style_if_changed(
                &self.mute_btn,
                &mut self.mute_style,
                "display:none;".to_owned(),
            );
            return;
        };
        let focused = view.focused_control == Some(VideoControlKind::Mute);
        let next_style = relative_rect_css(
            view.layout.bar_rect,
            mute_rect,
            &format!(
                "border:0;background:transparent;padding:0;margin:0;cursor:pointer;\
                 display:flex;align-items:center;justify-content:center;{}",
                focus_outline_css(focused)
            ),
        );
        update_style_if_changed(&self.mute_btn, &mut self.mute_style, next_style);
        let mute_key = (view.muted, text_rgba);
        if self.mute_svg_key != Some(mute_key) {
            self.mute_btn
                .set_inner_html(&mute_svg(view.muted, text_rgba));
            self.mute_svg_key = Some(mute_key);
        }
    }
}
