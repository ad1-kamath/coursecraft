//! The numbers behind Size and Position: the locked-object tooltip and the maths for
//! Scale, aspect-locked resizing and "Reset to original size". The section itself
//! is Properties › Object › Size and Position (`properties/size.rs`); the Scale rows
//! belong to the Picture section.

use coursecraft_course::Rect;

/// Largest width, height or position offset a Scale field offers, in slide pixels.
const MAX_SPAN: f32 = 20_000.0;

/// Why a locked object gives no Size & Position controls (BH-B7).
pub(crate) const LOCKED_TOOLTIP: &str =
    "Locked objects cannot be moved or resized. Unlock the object to change it.";

/// What the Scale fields measure against for an object that is not a picture: the object, the size
/// it had when the base was taken, and the frame size it had then.
type ScaleBase = (String, f32, f32, f32, f32);

/// The size the Scale fields measure against, for an object with no original size of its own.
///
/// `stored` is the base kept from the last frame. It still holds when the object's frame is the
/// one the base was last seen with (or the one the Scale field itself set). Any other change to the
/// size (a drag on the canvas, an undo, a Size field) takes a new base from the current size.
pub(crate) fn scale_base(stored: Option<&ScaleBase>, id: &str, frame: (f32, f32)) -> (f32, f32) {
    match stored {
        Some((sid, bw, bh, fw, fh)) if sid == id && (*fw, *fh) == frame => (*bw, *bh),
        _ => frame,
    }
}

/// The least and most a Scale field accepts, in percent.
pub(crate) const SCALE_RANGE: std::ops::RangeInclusive<f32> = 1.0..=10_000.0;

/// `frame` as a percentage of `base`; 100 when `base` is not positive.
pub(crate) fn scale_percent(frame: f32, base: f32) -> f32 {
    if base > 0.0 && base.is_finite() && frame.is_finite() {
        frame / base * 100.0
    } else {
        100.0
    }
}

/// Scale `(w, h)` down proportionally so neither side exceeds `max_dim`
/// (BH-B9): an aspect-locked resize of a tall object must not derive a
/// height past the frame maximum and then fail `object.set_frame`
/// outright — both sides shrink together, keeping the ratio.
pub(crate) fn clamped_aspect_pair(w: f32, h: f32, max_dim: f32) -> (f32, f32) {
    if !(w.is_finite() && h.is_finite() && max_dim.is_finite() && max_dim > 0.0) {
        return (w, h);
    }
    let mut scale = 1.0_f32;
    if w > max_dim {
        scale = scale.min(max_dim / w);
    }
    if h > max_dim {
        scale = scale.min(max_dim / h);
    }
    if scale.is_finite() && scale > 0.0 && scale < 1.0 {
        (w * scale, h * scale)
    } else {
        (w, h)
    }
}

/// The frame after Scale sets one side to `percent` of `base`. With
/// `lock_aspect` the other side follows by the same ratio. The top left stays.
pub(crate) fn scaled_frame(
    frame: Rect,
    base: (f32, f32),
    percent: f32,
    width_side: bool,
    lock_aspect: bool,
) -> Rect {
    let percent = percent.clamp(*SCALE_RANGE.start(), *SCALE_RANGE.end());
    let mut out = frame;
    if width_side {
        out.w = (base.0 * percent / 100.0).clamp(1.0, MAX_SPAN);
        if lock_aspect && frame.w > 0.0 {
            out.h = frame.h * out.w / frame.w;
            // Both sides shrink together past the panel maximum, instead
            // of clamping the derived side alone and breaking the ratio.
            let (w, h) = clamped_aspect_pair(out.w, out.h, MAX_SPAN);
            out.w = w.clamp(1.0, MAX_SPAN);
            out.h = h.clamp(1.0, MAX_SPAN);
        }
    } else {
        out.h = (base.1 * percent / 100.0).clamp(1.0, MAX_SPAN);
        if lock_aspect && frame.h > 0.0 {
            out.w = frame.w * out.h / frame.h;
            let (w, h) = clamped_aspect_pair(out.w, out.h, MAX_SPAN);
            out.w = w.clamp(1.0, MAX_SPAN);
            out.h = h.clamp(1.0, MAX_SPAN);
        }
    }
    out
}

/// A picture's original size in slide pixels: the source's natural size
/// narrowed by its crop. `None` for a size that is not positive.
pub(crate) fn original_size(
    natural: (f32, f32),
    crop: Option<coursecraft_course::CropRect>,
) -> Option<(f32, f32)> {
    let (cw, ch) = crop.map_or((1.0, 1.0), |c| (c.w.clamp(0.0, 1.0), c.h.clamp(0.0, 1.0)));
    let (w, h) = (natural.0 * cw, natural.1 * ch);
    (w.is_finite() && h.is_finite() && w >= 1.0 && h >= 1.0).then_some((w, h))
}

/// The frame "Reset to original size" sets: the original size, shrunk (keeping
/// the aspect ratio) to fit the slide, around the old centre and moved back
/// inside the slide.
pub(crate) fn reset_frame(frame: Rect, original: (f32, f32), slide: (f32, f32)) -> Rect {
    let (mut w, mut h) = original;
    let fit = (slide.0 / w).min(slide.1 / h).min(1.0);
    if fit.is_finite() && fit > 0.0 {
        w = (w * fit).max(1.0);
        h = (h * fit).max(1.0);
    }
    let cx = frame.x + frame.w / 2.0;
    let cy = frame.y + frame.h / 2.0;
    let x = (cx - w / 2.0).clamp(0.0, (slide.0 - w).max(0.0));
    let y = (cy - h / 2.0).clamp(0.0, (slide.1 - h).max(0.0));
    Rect { x, y, w, h }
}
