//! Per-slide mouse cursor resolution (M41 task 6).
//!
//! Pure resolution from a slide's [`SlideCursor`] plus whether the object
//! under the pointer is clickable, shared by the native/desktop player, the
//! editor Preview (both through [`crate::view::SlideView`]) and the
//! published web player's CSS cursor. The rule, also in
//! `docs/spec/triggers.md`:
//!
//! - no slide cursor: the existing hover behaviour (hand over clickable,
//!   grab over draggable, zoom-in over a zoomable picture, default arrow
//!   elsewhere) — [`ResolvedCursor::HoverDefault`];
//! - a built-in `none` cursor hides the pointer everywhere on the slide,
//!   even over clickable objects;
//! - over a clickable object any other slide cursor gives way to the hand,
//!   so learners still see what is clickable;
//! - otherwise the slide cursor itself shows: a built-in kind, or a custom
//!   picture drawn at the pointer (at most 64×64, hotspot clamped inside
//!   the picture).

use coursecraft_course::{BuiltinCursor, CURSOR_MAX_DRAW_PX, SlideCursor};
use egui::{CursorIcon, Vec2};

use crate::media::MediaCache;

/// What the pointer over the slide should show this frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedCursor {
    /// No slide cursor: keep the existing hover behaviour.
    HoverDefault,
    /// A built-in cursor (including hidden, for [`BuiltinCursor::None`]).
    Builtin(BuiltinCursor),
    /// A custom cursor picture, with its hotspot in picture pixels.
    Picture {
        /// Media path of the picture.
        src: String,
        /// Hotspot x in picture pixels (unclamped; hosts clamp to the size).
        hotspot_x: u32,
        /// Hotspot y in picture pixels (unclamped; hosts clamp to the size).
        hotspot_y: u32,
    },
}

/// Resolve the cursor for `cursor` (the slide's own setting) when the
/// pointer is over a clickable object (`clickable`) or not.
#[must_use]
pub fn resolve_cursor(cursor: Option<&SlideCursor>, clickable: bool) -> ResolvedCursor {
    let Some(cursor) = cursor else {
        return ResolvedCursor::HoverDefault;
    };
    match cursor {
        SlideCursor::Builtin {
            kind: BuiltinCursor::None,
        } => ResolvedCursor::Builtin(BuiltinCursor::None),
        _ if clickable => ResolvedCursor::Builtin(BuiltinCursor::Hand),
        SlideCursor::Builtin { kind } => ResolvedCursor::Builtin(*kind),
        SlideCursor::Picture {
            src,
            hotspot_x,
            hotspot_y,
        } => ResolvedCursor::Picture {
            src: src.clone(),
            hotspot_x: *hotspot_x,
            hotspot_y: *hotspot_y,
        },
    }
}

/// The egui cursor icon for a built-in kind.
#[must_use]
pub fn builtin_cursor_icon(kind: BuiltinCursor) -> CursorIcon {
    match kind {
        BuiltinCursor::Pointer => CursorIcon::Default,
        BuiltinCursor::Hand => CursorIcon::PointingHand,
        BuiltinCursor::Crosshair => CursorIcon::Crosshair,
        BuiltinCursor::Text => CursorIcon::Text,
        BuiltinCursor::Help => CursorIcon::Help,
        BuiltinCursor::Wait => CursorIcon::Wait,
        BuiltinCursor::NotAllowed => CursorIcon::NotAllowed,
        BuiltinCursor::None => CursorIcon::None,
    }
}

/// Where a cursor picture is drawn, in points: its display size (at most
/// [`CURSOR_MAX_DRAW_PX`] on each side, scaled down preserving aspect) and
/// the hotspot's offset from its top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CursorPictureLayout {
    /// Display size in points.
    pub size: Vec2,
    /// Hotspot offset from the top-left, in points (clamped inside).
    pub hotspot_offset: Vec2,
}

/// The picture size a cursor layout and hotspot picker must use for `src`:
/// its natural size in picture pixels. For an SVG the cached texture size
/// is only the rasterised target box (a 32×32 SVG rasterised at 256×256
/// reports 256×256), so the parsed natural size wins when the cache has
/// one; a raster picture's texture size already is its natural size. An
/// unusable natural size falls back to `texture_size`.
#[must_use]
pub fn cursor_natural_size(cache: &MediaCache, src: &str, texture_size: [u32; 2]) -> (u32, u32) {
    cache
        .natural_size(src)
        .filter(|(w, h)| w.is_finite() && h.is_finite() && *w > 0.0 && *h > 0.0)
        .map(|(w, h)| {
            (
                w.round().clamp(1.0, u32::MAX as f32) as u32,
                h.round().clamp(1.0, u32::MAX as f32) as u32,
            )
        })
        .unwrap_or((texture_size[0], texture_size[1]))
}

/// Lay out a cursor picture of `tex_w`×`tex_h` natural picture pixels.
/// Natural pixels map 1:1 to egui points (as a CSS `url()` cursor's pixels
/// map 1:1 to CSS pixels on the web), scaled down only when a side would
/// exceed [`CURSOR_MAX_DRAW_PX`] points — display DPI never shrinks the
/// picture or its hotspot; callers rasterise an SVG at a DPI-aware target
/// so it stays sharp. `None` for an empty picture.
#[must_use]
pub fn cursor_picture_layout(
    tex_w: u32,
    tex_h: u32,
    hotspot_x: u32,
    hotspot_y: u32,
) -> Option<CursorPictureLayout> {
    if tex_w == 0 || tex_h == 0 {
        return None;
    }
    let max_pt = CURSOR_MAX_DRAW_PX as f32;
    let scale = (max_pt / tex_w as f32)
        .min(max_pt / tex_h as f32)
        .clamp(0.0, 1.0);
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let clamp = |v: u32, max: u32| v.min(max.saturating_sub(1)) as f32;
    Some(CursorPictureLayout {
        size: Vec2::new(tex_w as f32 * scale, tex_h as f32 * scale),
        hotspot_offset: Vec2::new(
            clamp(hotspot_x, tex_w) * scale,
            clamp(hotspot_y, tex_h) * scale,
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn builtin(kind: BuiltinCursor) -> SlideCursor {
        SlideCursor::Builtin { kind }
    }

    #[test]
    fn no_slide_cursor_keeps_hover_default() {
        assert_eq!(resolve_cursor(None, false), ResolvedCursor::HoverDefault);
        assert_eq!(resolve_cursor(None, true), ResolvedCursor::HoverDefault);
    }

    #[test]
    fn hidden_cursor_wins_even_over_clickable() {
        let c = builtin(BuiltinCursor::None);
        assert_eq!(
            resolve_cursor(Some(&c), true),
            ResolvedCursor::Builtin(BuiltinCursor::None)
        );
        assert_eq!(
            resolve_cursor(Some(&c), false),
            ResolvedCursor::Builtin(BuiltinCursor::None)
        );
    }

    #[test]
    fn clickable_shows_hand_for_builtin_and_picture() {
        for c in [
            builtin(BuiltinCursor::Crosshair),
            builtin(BuiltinCursor::Text),
            SlideCursor::Picture {
                src: "p.png".into(),
                hotspot_x: 2,
                hotspot_y: 3,
            },
        ] {
            assert_eq!(
                resolve_cursor(Some(&c), true),
                ResolvedCursor::Builtin(BuiltinCursor::Hand),
                "{c:?}"
            );
        }
    }

    #[test]
    fn slide_cursor_shows_when_not_clickable() {
        assert_eq!(
            resolve_cursor(Some(&builtin(BuiltinCursor::Wait)), false),
            ResolvedCursor::Builtin(BuiltinCursor::Wait)
        );
        assert_eq!(
            resolve_cursor(
                Some(&SlideCursor::Picture {
                    src: "p.png".into(),
                    hotspot_x: 2,
                    hotspot_y: 3,
                }),
                false
            ),
            ResolvedCursor::Picture {
                src: "p.png".into(),
                hotspot_x: 2,
                hotspot_y: 3,
            }
        );
    }

    #[test]
    fn builtin_icons_match_kinds() {
        assert_eq!(
            builtin_cursor_icon(BuiltinCursor::Pointer),
            CursorIcon::Default
        );
        assert_eq!(
            builtin_cursor_icon(BuiltinCursor::Hand),
            CursorIcon::PointingHand
        );
        assert_eq!(
            builtin_cursor_icon(BuiltinCursor::Crosshair),
            CursorIcon::Crosshair
        );
        assert_eq!(builtin_cursor_icon(BuiltinCursor::Text), CursorIcon::Text);
        assert_eq!(builtin_cursor_icon(BuiltinCursor::Help), CursorIcon::Help);
        assert_eq!(builtin_cursor_icon(BuiltinCursor::Wait), CursorIcon::Wait);
        assert_eq!(
            builtin_cursor_icon(BuiltinCursor::NotAllowed),
            CursorIcon::NotAllowed
        );
        assert_eq!(builtin_cursor_icon(BuiltinCursor::None), CursorIcon::None);
    }

    #[test]
    fn picture_layout_scales_down_to_64_and_clamps_hotspot() {
        // 256×128: scaled to 64×32, hotspot 999 clamped to 255 then scaled.
        let layout = cursor_picture_layout(256, 128, 999, 64).expect("layout");
        assert_eq!(layout.size, Vec2::new(64.0, 32.0));
        assert_eq!(layout.hotspot_offset.x, 255.0 * 0.25);
        assert_eq!(layout.hotspot_offset.y, 16.0);
        // Small pictures keep their natural size (1 picture px = 1 point),
        // whatever the display DPI: 32×32 stays 32×32, never 16×16 on a
        // retina screen.
        let small = cursor_picture_layout(32, 32, 8, 4).expect("layout");
        assert_eq!(small.size, Vec2::new(32.0, 32.0));
        assert_eq!(small.hotspot_offset, Vec2::new(8.0, 4.0));
        let tiny = cursor_picture_layout(16, 16, 4, 4).expect("layout");
        assert_eq!(tiny.size, Vec2::new(16.0, 16.0));
        assert_eq!(tiny.hotspot_offset, Vec2::new(4.0, 4.0));
        let big = cursor_picture_layout(256, 256, 0, 0).expect("layout");
        assert_eq!(big.size, Vec2::new(64.0, 64.0));
        assert!(cursor_picture_layout(0, 10, 0, 0).is_none());
        assert!(cursor_picture_layout(10, 0, 0, 0).is_none());
    }
}
