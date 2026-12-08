//! Icons inside buttons (M83 step C): where the icon and the label go.
//!
//! The layout is pure so the desktop preview, the web player and the tests agree. The
//! icon takes a slot at the button's edge and the label is centred in what is left; an
//! icon-only button draws no label (the label stays the accessible name).

use coursecraft_course::ButtonIconPosition;
use egui::{Rect, pos2, vec2};

use crate::compose::ResolvedIcon;

/// A button's icon ready to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct ButtonIconVisual {
    pub icon: ResolvedIcon,
    pub position: ButtonIconPosition,
    /// The author's icon colour; `None` follows the label's ink.
    pub color: Option<egui::Color32>,
}

/// Where the icon and the label of a button go, in screen space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ButtonIconLayout {
    pub icon: Rect,
    /// The area left for the label. `None` when the button draws no label.
    pub label: Option<Rect>,
}

/// Split `rect` (the button's screen rectangle) between the icon and the label.
/// `scale` is screen pixels per slide pixel. A non-finite or empty rectangle gives an
/// empty icon, and the label keeps the whole rectangle.
#[must_use]
pub fn layout(
    rect: Rect,
    scale: f32,
    position: ButtonIconPosition,
    has_label: bool,
) -> ButtonIconLayout {
    let scale = if scale.is_finite() {
        scale.max(0.0)
    } else {
        0.0
    };
    let (w, h) = (rect.width(), rect.height());
    if !(w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 {
        return ButtonIconLayout {
            icon: Rect::from_min_size(rect.min, vec2(0.0, 0.0)),
            label: has_label.then_some(rect),
        };
    }
    let pad = (8.0 * scale).min(w * 0.2).min(h * 0.2);
    // Without a label, the icon sits alone in the middle whatever the position.
    let position = if has_label {
        position
    } else {
        ButtonIconPosition::Only
    };
    match position {
        ButtonIconPosition::Only => {
            let side = (h.min(w) * 0.6).max(0.0);
            ButtonIconLayout {
                icon: Rect::from_center_size(rect.center(), vec2(side, side)),
                label: None,
            }
        }
        ButtonIconPosition::Left | ButtonIconPosition::Right => {
            let side = (h * 0.5).min(w * 0.4).max(0.0);
            let y = rect.center().y - side * 0.5;
            if position == ButtonIconPosition::Left {
                let x = rect.left() + pad;
                let used = (x + side + pad * 0.5 - rect.left()).min(w);
                ButtonIconLayout {
                    icon: Rect::from_min_size(pos2(x, y), vec2(side, side)),
                    label: Some(Rect::from_min_max(
                        pos2(rect.left() + used, rect.top()),
                        rect.right_bottom(),
                    )),
                }
            } else {
                let x = rect.right() - pad - side;
                let used = (rect.right() - (x - pad * 0.5)).min(w);
                ButtonIconLayout {
                    icon: Rect::from_min_size(pos2(x, y), vec2(side, side)),
                    label: Some(Rect::from_min_max(
                        rect.left_top(),
                        pos2(rect.right() - used, rect.bottom()),
                    )),
                }
            }
        }
        ButtonIconPosition::Top => {
            let side = (h * 0.45).min(w * 0.5).max(0.0);
            let y = rect.top() + pad * 0.75;
            let used = (y + side - rect.top()).min(h);
            ButtonIconLayout {
                icon: Rect::from_min_size(pos2(rect.center().x - side * 0.5, y), vec2(side, side)),
                label: Some(Rect::from_min_max(
                    pos2(rect.left(), rect.top() + used),
                    rect.right_bottom(),
                )),
            }
        }
    }
}
