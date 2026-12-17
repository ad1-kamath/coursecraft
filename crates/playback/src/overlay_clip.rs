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
    /// Reserved for still-frame fallback coordination.
    pub needs_still: bool,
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
        if self.supports_clip_path != supports_clip_path {
            return false;
        }
        let Some(q_elem) = quantize_rect(elem) else {
            return false;
        };
        if self.elem != q_elem {
            return false;
        }
        let q_vis = visible_clip.and_then(quantize_rect);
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
        self.elem = quantize_rect(elem).unwrap_or([0, 0, 0, 0]);
        self.visible_clip = visible_clip.and_then(quantize_rect);
        self.cutouts.clear();
        for &c in cutouts {
            if let Some(clipped) = clip_to_elem_local(elem, c)
                && let Some(q_c) = quantize_rect(clipped)
            {
                self.cutouts.push(q_c);
            }
        }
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
    let visible_area = (vx1 - vx0) * (vy1 - vy0);
    let covered_area: f32 = disjoint
        .iter()
        .map(|&[x0, y0, x1, y1]| (x1 - x0) * (y1 - y0))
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
        let ym = 0.5 * (ya + yb);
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
    }
}
