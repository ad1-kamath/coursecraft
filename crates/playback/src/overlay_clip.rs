//! Pure geometry and CSS `clip-path: path(evenodd, ...)` builder for DOM overlay cutouts.
//!
//! Used by the web player and `WebBackend` to keep player chrome (control strip,
//! popups, tooltips, notices, captions, close buttons, focus rings) visible and
//! clickable above HTML `<video>`, `<iframe>`, embed cards, PDF links, DOM
//! captions, and per-video DOM controls.

use std::fmt::Write as _;

/// Layout parameters for a DOM video element and its DOM caption container.
#[derive(Debug, Clone, Copy)]
pub struct VideoOverlayLayout<'a> {
    /// Video element bounds in CSS pixels `[x, y, w, h]`, or `None` when hidden.
    pub rect: Option<[f32; 4]>,
    /// Optional visible crop bounds in CSS pixels `[x, y, w, h]` (e.g. slide bounds).
    pub visible_clip: Option<[f32; 4]>,
    /// Chrome cutout rectangles in CSS pixels `[x, y, w, h]` to punch out of the video.
    pub cutouts: &'a [[f32; 4]],
    /// Chrome cutout rectangles in CSS pixels `[x, y, w, h]` to punch out of DOM captions.
    pub caption_cutouts: &'a [[f32; 4]],
    /// Still-frame fallback flag.
    pub needs_still: bool,
    /// Whether the video is covered by a dialog layer (including feedback cards).
    pub covered_by_dialog: bool,
}

/// Maximum still capture dimension (px) when paused or one-shot.
pub const STILL_PAUSED_MAX_SIDE: u32 = 1280;
/// Maximum still capture dimension (px) while playing and covered.
pub const STILL_PLAYING_MAX_SIDE: u32 = 960;
/// Maximum still capture dimension (px) under adaptive slow fallback.
pub const STILL_SLOW_MAX_SIDE: u32 = 480;
/// Minimum interval (ms) between still captures while playing (~15 Hz).
pub const STILL_REFRESH_INTERVAL_MS: f64 = 66.0;
/// Minimum interval (ms) between still captures under adaptive slow fallback (4 Hz).
pub const STILL_SLOW_REFRESH_INTERVAL_MS: f64 = 250.0;
/// Capture duration (ms) above which a readback counts as slow.
pub const STILL_SLOW_THRESHOLD_MS: f64 = 8.0;
/// Consecutive slow captures before dropping to the adaptive slow fallback.
pub const STILL_SLOW_STREAK: u8 = 3;

/// Returns `(max_side_px, refresh_interval_ms)` for still-frame capture.
///
/// Playing videos refresh at 960 px / 66 ms (even behind a dialog that leaves
/// playback running) or 480 px / 250 ms after consecutive slow captures.
/// Paused/stopped videos capture once at 1280 px until sought.
#[must_use]
pub fn still_policy(playing: bool, _dialog: bool, slow: bool) -> (u32, Option<f64>) {
    if !playing {
        (STILL_PAUSED_MAX_SIDE, None)
    } else if slow {
        (STILL_SLOW_MAX_SIDE, Some(STILL_SLOW_REFRESH_INTERVAL_MS))
    } else {
        (STILL_PLAYING_MAX_SIDE, Some(STILL_REFRESH_INTERVAL_MS))
    }
}

/// Updates the slow-capture streak and adaptive fallback flag after a still
/// readback taking `elapsed_ms`. Three consecutive captures strictly slower
/// than [`STILL_SLOW_THRESHOLD_MS`] enable the slow fallback (`slow = true`);
/// any fast or non-finite duration resets the streak without clearing an
/// already-active `slow` flag.
pub fn record_still_capture_duration(elapsed_ms: f64, streak: &mut u8, slow: &mut bool) {
    if elapsed_ms.is_finite() && elapsed_ms > STILL_SLOW_THRESHOLD_MS {
        *streak = streak.saturating_add(1);
        if *streak >= STILL_SLOW_STREAK {
            *slow = true;
        }
    } else {
        *streak = 0;
    }
}

/// Computes proportional `(width, height)` for a still capture capped at `max_side`.
/// Returns `None` if any input dimension is `0`.
#[must_use]
pub fn capture_still_dimensions(video_w: u32, video_h: u32, max_side: u32) -> Option<(u32, u32)> {
    if video_w == 0 || video_h == 0 || max_side == 0 {
        return None;
    }
    let longest = video_w.max(video_h);
    if longest <= max_side {
        return Some((video_w, video_h));
    }
    let scale = f64::from(max_side) / f64::from(longest);
    let out_w = ((f64::from(video_w) * scale).round() as u32).clamp(1, max_side);
    let out_h = ((f64::from(video_h) * scale).round() as u32).clamp(1, max_side);
    Some((out_w, out_h))
}

/// Returns `true` when a still frame should be captured right now.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn should_capture_still(
    needs_still: bool,
    interval_ms: Option<f64>,
    has_still: bool,
    tainted: bool,
    now_ms: f64,
    last_capture_ms: Option<f64>,
    video_time_ms: Option<u64>,
    last_video_time_ms: Option<u64>,
) -> bool {
    if !needs_still || tainted {
        return false;
    }
    if !has_still {
        return true;
    }
    if let Some(interval) = interval_ms {
        let Some(last) = last_capture_ms else {
            return true;
        };
        if !now_ms.is_finite() || !last.is_finite() {
            return false;
        }
        let elapsed = now_ms - last;
        elapsed.is_finite() && elapsed >= interval
    } else {
        video_time_ms.is_some() && video_time_ms != last_video_time_ms
    }
}

/// Returns `true` if any cutout in `cutouts` intersects `elem` (clipped to `visible_clip`).
#[must_use]
pub fn rects_intersect_any(
    elem: [f32; 4],
    visible_clip: Option<[f32; 4]>,
    cutouts: &[[f32; 4]],
) -> bool {
    if !elem.iter().all(|v| v.is_finite()) || elem[2] <= 0.0 || elem[3] <= 0.0 {
        return false;
    }
    let clipped = match visible_clip {
        Some(vis) => {
            if !vis.iter().all(|v| v.is_finite()) || vis[2] <= 0.0 || vis[3] <= 0.0 {
                return false;
            }
            let x0 = elem[0].max(vis[0]);
            let y0 = elem[1].max(vis[1]);
            let x1 = (elem[0] + elem[2]).min(vis[0] + vis[2]);
            let y1 = (elem[1] + elem[3]).min(vis[1] + vis[3]);
            if x1 - x0 < 0.25 || y1 - y0 < 0.25 {
                return false;
            }
            [x0, y0, x1 - x0, y1 - y0]
        }
        None => elem,
    };
    cutouts
        .iter()
        .any(|&c| clip_to_elem_local(clipped, c).is_some())
}

/// Resulting clip state for a DOM overlay element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverlayClip {
    /// Element is fully visible with no `clip-path` needed.
    Full,
    /// Element is clipped to a CSS `path(evenodd, "...")` value.
    Cutout(String),
    /// Element is completely covered, outside `visible_clip`, or invalid.
    Hidden,
}

/// Quantized cache key (0.1 px units) to skip redundant DOM style writes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OverlayClipKey {
    valid: bool,
    elem: [i32; 4],
    visible_clip: Option<[i32; 4]>,
    cutouts: Vec<[i32; 4]>,
    supports_clip_path: bool,
}

impl OverlayClipKey {
    /// Returns `true` when the quantized inputs match this cached key without allocating.
    #[must_use]
    pub fn matches_inputs(
        &self,
        elem: [f32; 4],
        visible_clip: Option<[f32; 4]>,
        cutouts: &[[f32; 4]],
        supports_clip_path: bool,
    ) -> bool {
        if !self.valid || self.supports_clip_path != supports_clip_path {
            return false;
        }
        let Some(q_elem) = quantize_rect(elem) else {
            return false;
        };
        if self.elem != q_elem {
            return false;
        }
        let q_vis = match visible_clip {
            Some(r) => {
                let Some(q) = quantize_rect(r) else {
                    return false;
                };
                Some(q)
            }
            None => None,
        };
        if self.visible_clip != q_vis {
            return false;
        }
        let mut idx = 0usize;
        for &c in cutouts {
            let Some(clipped) = clip_to_elem_local(elem, c) else {
                continue;
            };
            let Some(q_c) = quantize_rect(clipped) else {
                continue;
            };
            if self.cutouts.get(idx) != Some(&q_c) {
                return false;
            }
            idx += 1;
        }
        idx == self.cutouts.len()
    }

    /// Updates this key in-place from the given inputs, reusing its internal buffer.
    pub fn update_from_inputs(
        &mut self,
        elem: [f32; 4],
        visible_clip: Option<[f32; 4]>,
        cutouts: &[[f32; 4]],
        supports_clip_path: bool,
    ) {
        self.supports_clip_path = supports_clip_path;
        let q_elem = quantize_rect(elem);
        let q_vis = match visible_clip {
            Some(r) => quantize_rect(r).map(Some),
            None => Some(None),
        };
        self.cutouts.clear();
        let (Some(q_elem), Some(q_vis)) = (q_elem, q_vis) else {
            self.valid = false;
            self.elem = [0, 0, 0, 0];
            self.visible_clip = None;
            return;
        };
        self.valid = true;
        self.elem = q_elem;
        self.visible_clip = q_vis;
        for &c in cutouts {
            if let Some(clipped) = clip_to_elem_local(elem, c)
                && let Some(q_c) = quantize_rect(clipped)
            {
                self.cutouts.push(q_c);
            }
        }
    }
}

/// Action to apply to a DOM element after evaluating [`CachedOverlayClip::evaluate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CachedClipAction {
    /// Quantized inputs did not change and the element is already visible.
    UnchangedVisible,
    /// Quantized inputs did not change and the element must remain hidden (`display: none`).
    /// If the caller temporarily revealed the element to measure its bounding rect,
    /// it must immediately restore `display: none`.
    UnchangedHidden,
    /// Quantized inputs changed (or cache was empty); apply the new [`OverlayClip`].
    Apply(OverlayClip),
}

/// Cached clip state for a DOM overlay element (such as a video, iframe, DOM
/// caption container, or PDF link). Tracks visibility and `clip-path` state so
/// self-sized elements can temporarily reveal to measure `getBoundingClientRect`
/// without sticking hidden or flashing visible across frames.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CachedOverlayClip {
    key: Option<OverlayClipKey>,
    hidden: bool,
    has_clip_path: bool,
}

impl CachedOverlayClip {
    /// Clears cached key, hidden state, and clip-path tracking (call after
    /// explicitly setting `display` and removing `clip-path` on the element).
    pub fn reset(&mut self) {
        self.key = None;
        self.hidden = false;
        self.has_clip_path = false;
    }

    /// Invalidates the cached key without forgetting whether the element
    /// currently has `display: none` or an active `clip-path`.
    pub fn invalidate(&mut self) {
        self.key = None;
    }

    /// Resets the cache for an unclipped pass (empty cutouts) and returns
    /// whether a `clip-path` property was previously applied and must be removed.
    pub fn take_clip_path(&mut self) -> bool {
        self.key = None;
        self.hidden = false;
        std::mem::replace(&mut self.has_clip_path, false)
    }

    /// Whether the element may currently have `display: none` (never evaluated
    /// since creation/reset/invalidation, or hidden on the previous frame) and
    /// therefore must be temporarily shown before calling `getBoundingClientRect`.
    #[must_use]
    pub fn needs_show_to_measure(&self) -> bool {
        self.key.is_none() || self.hidden
    }

    /// Whether the last evaluated clip hid the element.
    #[must_use]
    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// Evaluates the element's clip against the cached key and updates state.
    #[must_use]
    pub fn evaluate(
        &mut self,
        elem: [f32; 4],
        visible_clip: Option<[f32; 4]>,
        cutouts: &[[f32; 4]],
        supports_clip_path: bool,
    ) -> CachedClipAction {
        if self
            .key
            .as_ref()
            .is_some_and(|k| k.matches_inputs(elem, visible_clip, cutouts, supports_clip_path))
        {
            return if self.hidden {
                CachedClipAction::UnchangedHidden
            } else {
                CachedClipAction::UnchangedVisible
            };
        }
        let key = self.key.get_or_insert_with(OverlayClipKey::default);
        key.update_from_inputs(elem, visible_clip, cutouts, supports_clip_path);
        let clip = compute_overlay_clip(elem, visible_clip, cutouts, supports_clip_path);
        self.hidden = matches!(clip, OverlayClip::Hidden);
        self.has_clip_path = matches!(clip, OverlayClip::Cutout(_));
        CachedClipAction::Apply(clip)
    }
}

fn quantize_coord(v: f32) -> Option<i32> {
    if !v.is_finite() {
        return None;
    }
    let scaled = (v * 10.0).round().clamp(-1_000_000_000.0, 1_000_000_000.0);
    Some(scaled as i32)
}

fn quantize_rect(r: [f32; 4]) -> Option<[i32; 4]> {
    Some([
        quantize_coord(r[0])?,
        quantize_coord(r[1])?,
        quantize_coord(r[2])?,
        quantize_coord(r[3])?,
    ])
}

fn clip_to_elem_local(elem: [f32; 4], cutout: [f32; 4]) -> Option<[f32; 4]> {
    if !elem.iter().all(|v| v.is_finite()) || !cutout.iter().all(|v| v.is_finite()) {
        return None;
    }
    if elem[2] <= 0.0 || elem[3] <= 0.0 || cutout[2] <= 0.0 || cutout[3] <= 0.0 {
        return None;
    }
    let x0 = (cutout[0] - elem[0]).max(0.0);
    let y0 = (cutout[1] - elem[1]).max(0.0);
    let x1 = (cutout[0] + cutout[2] - elem[0]).min(elem[2]);
    let y1 = (cutout[1] + cutout[3] - elem[1]).min(elem[3]);
    if x1 - x0 < 0.25 || y1 - y0 < 0.25 {
        return None;
    }
    Some([x0, y0, x1 - x0, y1 - y0])
}

/// Computes the CSS `OverlayClip` for an element at `elem` (`[x, y, w, h]`).
#[must_use]
pub fn compute_overlay_clip(
    elem: [f32; 4],
    visible_clip: Option<[f32; 4]>,
    cutouts: &[[f32; 4]],
    supports_clip_path: bool,
) -> OverlayClip {
    let [ex, ey, ew, eh] = elem;
    if !elem.iter().all(|v| v.is_finite()) || ew < 0.25 || eh < 0.25 {
        return OverlayClip::Hidden;
    }

    let (vx0, vy0, vx1, vy1) = match visible_clip {
        Some([cx, cy, cw, ch]) => {
            if !cx.is_finite()
                || !cy.is_finite()
                || !cw.is_finite()
                || !ch.is_finite()
                || cw <= 0.0
                || ch <= 0.0
            {
                return OverlayClip::Hidden;
            }
            let x0 = (cx - ex).max(0.0);
            let y0 = (cy - ey).max(0.0);
            let x1 = (cx + cw - ex).min(ew);
            let y1 = (cy + ch - ey).min(eh);
            if x1 - x0 < 0.25 || y1 - y0 < 0.25 {
                return OverlayClip::Hidden;
            }
            (x0, y0, x1, y1)
        }
        None => (0.0, 0.0, ew, eh),
    };

    let mut clipped: Vec<[f32; 4]> = Vec::new();
    for &[kx, ky, kw, kh] in cutouts {
        if !kx.is_finite()
            || !ky.is_finite()
            || !kw.is_finite()
            || !kh.is_finite()
            || kw <= 0.0
            || kh <= 0.0
        {
            continue;
        }
        let x0 = (kx - ex).max(vx0);
        let y0 = (ky - ey).max(vy0);
        let x1 = (kx + kw - ex).min(vx1);
        let y1 = (ky + kh - ey).min(vy1);
        if x1 - x0 >= 0.25 && y1 - y0 >= 0.25 {
            clipped.push([x0, y0, x1, y1]);
        }
    }

    let is_full_box = vx0 <= 0.25 && vy0 <= 0.25 && (ew - vx1) <= 0.25 && (eh - vy1) <= 0.25;
    if clipped.is_empty() && is_full_box {
        return OverlayClip::Full;
    }
    if !supports_clip_path {
        return OverlayClip::Hidden;
    }

    let disjoint = disjoint_rect_union(&clipped);
    let visible_area = f64::from(vx1 - vx0) * f64::from(vy1 - vy0);
    let covered_area: f64 = disjoint
        .iter()
        .map(|&[x0, y0, x1, y1]| f64::from(x1 - x0) * f64::from(y1 - y0))
        .sum();
    if covered_area >= visible_area - 0.5 {
        return OverlayClip::Hidden;
    }

    let mut path = String::with_capacity(64 + disjoint.len() * 40);
    let _ = write!(
        path,
        "path(evenodd, \"M{vx0:.1} {vy0:.1} H{vx1:.1} V{vy1:.1} H{vx0:.1} Z"
    );
    for [x0, y0, x1, y1] in disjoint {
        let _ = write!(path, " M{x0:.1} {y0:.1} H{x1:.1} V{y1:.1} H{x0:.1} Z");
    }
    path.push_str("\")");
    OverlayClip::Cutout(path)
}

fn bounding_union(rects: &[[f32; 4]]) -> Vec<[f32; 4]> {
    let Some(&first) = rects.first() else {
        return Vec::new();
    };
    let mut b = first;
    for &r in &rects[1..] {
        b[0] = b[0].min(r[0]);
        b[1] = b[1].min(r[1]);
        b[2] = b[2].max(r[2]);
        b[3] = b[3].max(r[3]);
    }
    vec![b]
}

/// Computes a disjoint rectangle decomposition of `rects` (`[x0, y0, x1, y1]`)
/// using a y-slab sweep so `evenodd` fill never sees overlapping interiors.
fn disjoint_rect_union(rects: &[[f32; 4]]) -> Vec<[f32; 4]> {
    if rects.is_empty() {
        return Vec::new();
    }
    if rects.len() == 1 {
        return rects.to_vec();
    }
    if rects.len() > 256 {
        return bounding_union(rects);
    }

    let mut ys = Vec::with_capacity(rects.len() * 2);
    for &r in rects {
        ys.push(r[1]);
        ys.push(r[3]);
    }
    ys.sort_by(f32::total_cmp);
    let mut unique_ys: Vec<f32> = Vec::with_capacity(ys.len());
    for y in ys {
        if unique_ys.last().is_none_or(|&prev| y - prev > 0.05) {
            unique_ys.push(y);
        }
    }

    struct Slab {
        y0: f32,
        y1: f32,
        xs: Vec<[f32; 2]>,
    }

    let mut slabs: Vec<Slab> = Vec::new();
    let mut total_rects = 0usize;
    let mut intervals: Vec<[f32; 2]> = Vec::new();

    for pair in unique_ys.windows(2) {
        let ya = pair[0];
        let yb = pair[1];
        if yb - ya <= 0.05 {
            continue;
        }
        let ym = ya + 0.5 * (yb - ya);
        intervals.clear();
        for &r in rects {
            if r[1] <= ym && r[3] >= ym {
                intervals.push([r[0], r[2]]);
            }
        }
        if intervals.is_empty() {
            continue;
        }
        intervals.sort_by(|a, b| a[0].total_cmp(&b[0]));

        let mut merged: Vec<[f32; 2]> = Vec::with_capacity(intervals.len());
        for &[x0, x1] in &intervals {
            if let Some(last) = merged.last_mut()
                && x0 <= last[1] + 0.05
            {
                last[1] = last[1].max(x1);
            } else {
                merged.push([x0, x1]);
            }
        }

        if let Some(prev) = slabs.last_mut()
            && (ya - prev.y1).abs() <= 0.05
            && prev.xs.len() == merged.len()
            && prev
                .xs
                .iter()
                .zip(merged.iter())
                .all(|(a, b)| (a[0] - b[0]).abs() <= 0.05 && (a[1] - b[1]).abs() <= 0.05)
        {
            prev.y1 = yb;
            continue;
        }

        total_rects += merged.len();
        if total_rects > 512 {
            return bounding_union(rects);
        }
        slabs.push(Slab {
            y0: ya,
            y1: yb,
            xs: merged,
        });
    }

    let mut out = Vec::with_capacity(total_rects);
    for slab in slabs {
        for [x0, x1] in slab.xs {
            out.push([x0, slab.y0, x1, slab.y1]);
        }
    }
    out
}

/// Returns whether the browser supports `clip-path: path(evenodd, ...)`, cached once.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn browser_supports_clip_path_evenodd() -> bool {
    thread_local! {
        static SUPPORTED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    }
    SUPPORTED.with(|cell| {
        if let Some(v) = cell.get() {
            return v;
        }
        let supported = check_css_supports();
        cell.set(Some(supported));
        supported
    })
}

#[cfg(target_arch = "wasm32")]
fn check_css_supports() -> bool {
    let Some(win) = web_sys::window() else {
        return false;
    };
    let Ok(css_obj) = js_sys::Reflect::get(&win, &wasm_bindgen::JsValue::from_str("CSS")) else {
        return false;
    };
    let Ok(supports_val) =
        js_sys::Reflect::get(&css_obj, &wasm_bindgen::JsValue::from_str("supports"))
    else {
        return false;
    };
    let Ok(func) = wasm_bindgen::JsCast::dyn_into::<js_sys::Function>(supports_val) else {
        return false;
    };
    let prop = wasm_bindgen::JsValue::from_str("clip-path");
    let val = wasm_bindgen::JsValue::from_str("path(evenodd, \"M0 0 H1 V1 H0 Z\")");
    func.call2(&css_obj, &prop, &val)
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// Applies `rect` and `clip` to a DOM element's inline `CSSStyleDeclaration`.
#[cfg(target_arch = "wasm32")]
pub fn apply_element_overlay_clip(
    style: &web_sys::CssStyleDeclaration,
    rect: [f32; 4],
    clip: &OverlayClip,
) {
    match clip {
        OverlayClip::Hidden => {
            let _ = style.set_property("display", "none");
            let _ = style.remove_property("clip-path");
            let _ = style.remove_property("-webkit-clip-path");
        }
        OverlayClip::Full => {
            let [x, y, w, h] = rect;
            let _ = style.set_property("display", "block");
            let _ = style.set_property("left", &format!("{x}px"));
            let _ = style.set_property("top", &format!("{y}px"));
            let _ = style.set_property("width", &format!("{w}px"));
            let _ = style.set_property("height", &format!("{h}px"));
            let _ = style.remove_property("clip-path");
            let _ = style.remove_property("-webkit-clip-path");
        }
        OverlayClip::Cutout(path) => {
            let [x, y, w, h] = rect;
            let _ = style.set_property("display", "block");
            let _ = style.set_property("left", &format!("{x}px"));
            let _ = style.set_property("top", &format!("{y}px"));
            let _ = style.set_property("width", &format!("{w}px"));
            let _ = style.set_property("height", &format!("{h}px"));
            let _ = style.set_property("clip-path", path);
            let _ = style.set_property("-webkit-clip-path", path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_evenodd_rects(css: &str) -> Vec<[f32; 4]> {
        let inner = css
            .strip_prefix("path(evenodd, \"")
            .and_then(|s| s.strip_suffix("\")"))
            .expect("valid path(evenodd, ...)");
        let mut rects = Vec::new();
        for seg in inner.split('M').skip(1) {
            let tokens: Vec<&str> = seg.split_whitespace().collect();
            assert_eq!(tokens.len(), 6, "unexpected subpath: {seg}");
            let x0: f32 = tokens[0].parse().expect("x0");
            let y0: f32 = tokens[1].parse().expect("y0");
            let x1: f32 = tokens[2].strip_prefix('H').expect("H").parse().expect("x1");
            let y1: f32 = tokens[3].strip_prefix('V').expect("V").parse().expect("y1");
            rects.push([x0, y0, x1, y1]);
        }
        rects
    }

    #[test]
    fn m100_s16a_evenodd_path_single_and_overlapping_cutouts() {
        let elem = [100.0, 100.0, 400.0, 300.0];
        // Single cutout
        let single = compute_overlay_clip(elem, None, &[[150.0, 120.0, 100.0, 40.0]], true);
        let OverlayClip::Cutout(css) = single else {
            panic!("expected Cutout, got {single:?}");
        };
        let rects = parse_evenodd_rects(&css);
        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0], [0.0, 0.0, 400.0, 300.0]);
        assert_eq!(rects[1], [50.0, 20.0, 150.0, 60.0]);

        // Two overlapping cutouts must produce disjoint y-slab subpaths (zero overlapping interiors)
        let overlap = compute_overlay_clip(
            elem,
            None,
            &[[120.0, 120.0, 100.0, 80.0], [180.0, 160.0, 100.0, 80.0]],
            true,
        );
        let OverlayClip::Cutout(css) = overlap else {
            panic!("expected Cutout, got {overlap:?}");
        };
        let rects = parse_evenodd_rects(&css);
        assert_eq!(rects[0], [0.0, 0.0, 400.0, 300.0]);
        let holes = &rects[1..];
        assert!(
            holes.len() >= 3,
            "expected >=3 disjoint slabs, got {holes:?}"
        );
        for i in 0..holes.len() {
            for j in (i + 1)..holes.len() {
                let a = holes[i];
                let b = holes[j];
                let ix = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
                let iy = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
                assert!(
                    ix * iy < 0.01,
                    "cutout holes {a:?} and {b:?} overlap with area {}",
                    ix * iy
                );
            }
        }

        // Touching cutouts with same Y merge horizontally, and vertically adjacent
        // identical slabs merge vertically.
        let merged = compute_overlay_clip(
            elem,
            None,
            &[
                [120.0, 120.0, 60.0, 40.0],
                [180.0, 120.0, 60.0, 40.0],
                [120.0, 160.0, 120.0, 40.0],
            ],
            true,
        );
        let OverlayClip::Cutout(css) = merged else {
            panic!("expected Cutout, got {merged:?}");
        };
        let rects = parse_evenodd_rects(&css);
        assert_eq!(rects.len(), 2, "expected merged single hole: {rects:?}");
        assert_eq!(rects[1], [20.0, 20.0, 140.0, 100.0]);
    }

    #[test]
    fn m100_s16a_full_cover_crop_and_feature_fallback() {
        let elem = [50.0, 50.0, 200.0, 100.0];
        // Full coverage returns Hidden
        assert_eq!(
            compute_overlay_clip(elem, None, &[[0.0, 0.0, 300.0, 300.0]], true),
            OverlayClip::Hidden
        );

        // Partial visible_clip crops outer subpath
        let cropped = compute_overlay_clip(elem, Some([100.0, 50.0, 200.0, 100.0]), &[], true);
        let OverlayClip::Cutout(css) = cropped else {
            panic!("expected Cutout for cropped element, got {cropped:?}");
        };
        let rects = parse_evenodd_rects(&css);
        assert_eq!(rects, vec![[50.0, 0.0, 200.0, 100.0]]);

        // Feature fallback: !supports_clip_path returns Hidden on overlap/crop, Full when disjoint
        assert_eq!(
            compute_overlay_clip(elem, None, &[[100.0, 80.0, 20.0, 20.0]], false),
            OverlayClip::Hidden
        );
        assert_eq!(
            compute_overlay_clip(elem, Some([100.0, 50.0, 200.0, 100.0]), &[], false),
            OverlayClip::Hidden
        );
        assert_eq!(
            compute_overlay_clip(elem, None, &[[400.0, 400.0, 50.0, 50.0]], false),
            OverlayClip::Full
        );
    }

    #[test]
    fn m100_s16a_hostile_rects_and_cache_key_stability() {
        assert_eq!(
            compute_overlay_clip([f32::NAN, 0.0, 100.0, 100.0], None, &[], true),
            OverlayClip::Hidden
        );
        assert_eq!(
            compute_overlay_clip([0.0, 0.0, f32::INFINITY, 100.0], None, &[], true),
            OverlayClip::Hidden
        );
        assert_eq!(
            compute_overlay_clip([0.0, 0.0, -10.0, 100.0], None, &[], true),
            OverlayClip::Hidden
        );

        let elem = [10.0, 10.0, 300.0, 200.0];
        let mut many = Vec::new();
        for i in 0..320 {
            let x = 15.0 + (i % 16) as f32 * 5.0;
            let y = 15.0 + (i / 16) as f32 * 5.0;
            many.push([x, y, 4.0, 4.0]);
        }
        many.push([f32::NAN, f32::NEG_INFINITY, 10.0, 10.0]);
        many.push([20.0, 20.0, -5.0, 10.0]);
        let res = compute_overlay_clip(elem, None, &many, true);
        assert!(matches!(res, OverlayClip::Cutout(_)));

        let cutouts = [[50.0, 50.0, 40.0, 20.0], [500.0, 500.0, 10.0, 10.0]];
        let mut key = OverlayClipKey::default();
        key.update_from_inputs(elem, None, &cutouts, true);
        // Sub-0.05 px jitter matches without mismatch
        assert!(key.matches_inputs(
            [10.02, 10.01, 300.0, 200.0],
            None,
            &[[50.01, 50.02, 40.0, 20.0], [900.0, 900.0, 10.0, 10.0]],
            true
        ));
        // Moving cutout or toggling support invalidates key
        assert!(!key.matches_inputs(elem, None, &[[60.0, 50.0, 40.0, 20.0]], true));
        assert!(!key.matches_inputs(elem, None, &cutouts, false));
        // Hostile NaN visible_clip must never falsely match a cached None visible_clip
        assert!(!key.matches_inputs(elem, Some([f32::NAN, 0.0, 100.0, 100.0]), &cutouts, true));
        // And after updating with a hostile NaN visible_clip, a valid None must not match
        key.update_from_inputs(elem, Some([f32::NAN, 0.0, 100.0, 100.0]), &cutouts, true);
        assert!(!key.matches_inputs(elem, None, &cutouts, true));

        // Huge finite coordinates (> f32::MAX / 2) in disjoint_rect_union must not overflow midpoint
        let y0 = f32::MAX * 0.6;
        let y1 = f32::MAX * 0.7;
        let y2 = f32::MAX * 0.8;
        assert!(
            (y0 + y1).is_infinite(),
            "precondition: ya + yb overflows f32"
        );
        let huge_rects = [[0.0, y0, 100.0, y1], [50.0, y1 * 0.95, 150.0, y2]];
        let union = disjoint_rect_union(&huge_rects);
        assert!(
            !union.is_empty(),
            "huge finite rects must not be dropped by midpoint overflow"
        );
    }

    #[test]
    fn m100_s16a_cached_overlay_state_recovers_from_hidden_and_stays_hidden_across_frames() {
        let elem = [100.0, 500.0, 200.0, 40.0];
        let disjoint_strip = [[0.0, 680.0, 1280.0, 40.0]];
        let covering_popup = [[80.0, 480.0, 260.0, 80.0]];
        let partial_popup = [[100.0, 500.0, 80.0, 40.0]];

        // (a) Starting from freshly reset state (simulating display:none after creation or drawer/gate)
        // with non-empty disjoint cutouts requires revealing to measure and resolves to Full.
        let mut cache = CachedOverlayClip::default();
        assert!(cache.needs_show_to_measure());
        assert_eq!(
            cache.evaluate(elem, None, &disjoint_strip, true),
            CachedClipAction::Apply(OverlayClip::Full)
        );
        assert!(!cache.is_hidden());
        assert!(!cache.needs_show_to_measure());

        // Same inputs next frame: stays unchanged visible without needing temporary show.
        assert_eq!(
            cache.evaluate(elem, None, &disjoint_strip, true),
            CachedClipAction::UnchangedVisible
        );

        // (b) Covering cutout on frame N hides the element.
        assert_eq!(
            cache.evaluate(elem, None, &covering_popup, true),
            CachedClipAction::Apply(OverlayClip::Hidden)
        );
        assert!(cache.is_hidden());
        assert!(cache.needs_show_to_measure());

        // Frame N+1 with identical covering inputs must return UnchangedHidden so the caller
        // restores display:none after temporarily revealing to measure getBoundingClientRect().
        assert_eq!(
            cache.evaluate(elem, None, &covering_popup, true),
            CachedClipAction::UnchangedHidden
        );
        assert!(cache.is_hidden());

        // Frame N+2: covering popup shrinks to partial overlap -> recovers with Cutout.
        let action = cache.evaluate(elem, None, &partial_popup, true);
        assert!(matches!(
            action,
            CachedClipAction::Apply(OverlayClip::Cutout(_))
        ));
        assert!(!cache.is_hidden());

        // Invalidation (e.g. caption look change) forces re-measurement while remembering clip-path.
        cache.invalidate();
        assert!(cache.needs_show_to_measure());
        assert!(cache.take_clip_path());
        assert!(!cache.take_clip_path());

        // Reset after full-frame hide (e.g. drawer opens & closes) recovers cleanly.
        cache.reset();
        assert!(cache.needs_show_to_measure());
        assert_eq!(
            cache.evaluate(elem, None, &disjoint_strip, true),
            CachedClipAction::Apply(OverlayClip::Full)
        );
    }

    #[test]
    fn m100_s16b_still_capture_policy_and_dimensions() {
        assert_eq!(still_policy(false, false, false), (1280, None));
        assert_eq!(still_policy(false, true, false), (1280, None));
        assert_eq!(still_policy(true, false, false), (960, Some(66.0)));
        assert_eq!(still_policy(true, true, false), (960, Some(66.0)));
        assert_eq!(still_policy(true, false, true), (480, Some(250.0)));
        assert_eq!(still_policy(true, true, true), (480, Some(250.0)));

        assert_eq!(capture_still_dimensions(0, 1080, 960), None);
        assert_eq!(capture_still_dimensions(1920, 0, 960), None);
        assert_eq!(capture_still_dimensions(1920, 1080, 0), None);
        assert_eq!(capture_still_dimensions(640, 360, 960), Some((640, 360)));
        assert_eq!(capture_still_dimensions(1920, 1080, 960), Some((960, 540)));
        assert_eq!(
            capture_still_dimensions(1920, 1080, 1280),
            Some((1280, 720))
        );
        assert_eq!(capture_still_dimensions(1080, 1920, 480), Some((270, 480)));

        // Uncovered or tainted: never capture.
        assert!(!should_capture_still(
            false,
            Some(66.0),
            false,
            false,
            100.0,
            None,
            Some(0),
            None
        ));
        assert!(!should_capture_still(
            true,
            Some(66.0),
            false,
            true,
            100.0,
            None,
            Some(0),
            None
        ));

        // Paused: captures immediately on first overlap, then only on seek.
        assert!(should_capture_still(
            true,
            None,
            false,
            false,
            100.0,
            None,
            Some(1000),
            None
        ));
        assert!(!should_capture_still(
            true,
            None,
            true,
            false,
            500.0,
            Some(100.0),
            Some(1000),
            Some(1000)
        ));
        assert!(should_capture_still(
            true,
            None,
            true,
            false,
            500.0,
            Some(100.0),
            Some(2500),
            Some(1000)
        ));

        // Playing: refreshes at >= interval_ms.
        assert!(!should_capture_still(
            true,
            Some(66.0),
            true,
            false,
            150.0,
            Some(100.0),
            Some(1050),
            Some(1000)
        ));
        assert!(should_capture_still(
            true,
            Some(66.0),
            true,
            false,
            166.0,
            Some(100.0),
            Some(1066),
            Some(1000)
        ));

        // Intersection check respects visible_clip.
        let elem = [100.0, 100.0, 300.0, 200.0];
        assert!(!rects_intersect_any(
            elem,
            None,
            &[[10.0, 10.0, 50.0, 50.0]]
        ));
        assert!(rects_intersect_any(
            elem,
            None,
            &[[150.0, 150.0, 40.0, 40.0]]
        ));
        assert!(!rects_intersect_any(
            elem,
            Some([100.0, 100.0, 100.0, 100.0]),
            &[[250.0, 150.0, 40.0, 40.0]],
        ));
    }

    #[test]
    fn m100_s16b_still_capture_slow_fallback_streak() {
        let mut streak = 0u8;
        let mut slow = false;
        record_still_capture_duration(9.0, &mut streak, &mut slow);
        record_still_capture_duration(10.0, &mut streak, &mut slow);
        assert_eq!((streak, slow), (2, false));
        assert_eq!(still_policy(true, false, slow), (960, Some(66.0)));

        // Fast capture (and exact 8.0 ms threshold) resets the streak.
        record_still_capture_duration(8.0, &mut streak, &mut slow);
        assert_eq!((streak, slow), (0, false));

        // Non-finite durations reset the streak and never trigger slow fallback.
        record_still_capture_duration(12.0, &mut streak, &mut slow);
        record_still_capture_duration(12.0, &mut streak, &mut slow);
        record_still_capture_duration(f64::NAN, &mut streak, &mut slow);
        assert_eq!((streak, slow), (0, false));
        record_still_capture_duration(f64::INFINITY, &mut streak, &mut slow);
        record_still_capture_duration(f64::NEG_INFINITY, &mut streak, &mut slow);
        assert_eq!((streak, slow), (0, false));

        // Three consecutive > 8 ms captures flip slow = true -> 480 px / 250 ms.
        record_still_capture_duration(8.1, &mut streak, &mut slow);
        record_still_capture_duration(9.5, &mut streak, &mut slow);
        assert!(!slow);
        record_still_capture_duration(11.0, &mut streak, &mut slow);
        assert_eq!((streak, slow), (3, true));
        assert_eq!(still_policy(true, false, slow), (480, Some(250.0)));

        // Fast capture resets streak while keeping slow active until uncovered.
        record_still_capture_duration(2.0, &mut streak, &mut slow);
        assert_eq!((streak, slow), (0, true));
    }
}
