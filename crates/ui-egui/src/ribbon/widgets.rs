//! Ribbon controls: large and small (split) buttons, icon toggles, combo fields and
//! the shared ▾ popup.
//!
//! Ported from DeckCraft `crates/ui-egui/src/widgets.rs` at commit 7fbdc085
//! (MIT OR Apache-2.0, same licence as CourseCraft), redrawn with CourseCraft's
//! palette (`coursecraft_render::palette`, DESIGN.md) and Phosphor icons.

use coursecraft_render::{Icon, Palette, palette};
use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Response, Sense,
    Stroke, Ui, pos2, vec2,
};

/// Height of a group's control area (above its caption).
pub const CONTROLS_H: f32 = 66.0;
/// Height of a group's caption row.
pub const CAPTION_H: f32 = 16.0;
/// Height of a small control; three fit in [`CONTROLS_H`].
pub const SMALL_H: f32 = 22.0;

/// Measured ribbon row heights for the active language's font.
///
/// English keeps the default constants (`CONTROLS_H`, `CAPTION_H`, `SMALL_H`,
/// `super::STRIP_H`); taller scripts grow only by the extra height their laid-out
/// text actually needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RibbonMetrics {
    pub strip_h: f32,
    pub controls_h: f32,
    pub caption_h: f32,
    pub small_h: f32,
}

impl Default for RibbonMetrics {
    fn default() -> Self {
        Self {
            strip_h: super::STRIP_H,
            controls_h: CONTROLS_H,
            caption_h: CAPTION_H,
            small_h: SMALL_H,
        }
    }
}

/// Width of the ▾ strip at the right of a small/toggle split control.
const SMALL_SPLIT_ARROW_W: f32 = 18.0;
const LABEL_SIZE: f32 = 11.5;
const SMALL_LABEL_SIZE: f32 = 12.0;
const LARGE_ICON: f32 = 26.0;
const SMALL_ICON: f32 = 16.0;

fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("phosphor".into()))
}

fn paint_icon(painter: &Painter, center: Pos2, icon: Icon, size: f32, color: Color32) {
    painter.text(
        center,
        Align2::CENTER_CENTER,
        icon.codepoint(),
        icon_font(size),
        color,
    );
}

fn text_width(ui: &Ui, text: &str, size: f32) -> f32 {
    ui.painter()
        .layout_no_wrap(
            text.to_owned(),
            FontId::proportional(size),
            Color32::PLACEHOLDER,
        )
        .size()
        .x
}

/// The fill behind a control in its current state, if any.
///
/// A selected control under the pointer gets a stronger accent tint, so hover stays
/// visible on selected controls too.
fn fill(ui: &Ui, r: &Response, selected: bool, p: &Palette) -> Option<Color32> {
    if !r.sense.senses_click() {
        return None;
    }
    let hovered = r.hovered() && ui.is_enabled();
    if selected {
        if hovered {
            Some(crate::widgets::selected_hover_fill(p))
        } else {
            Some(p.accent_subtle)
        }
    } else if r.is_pointer_button_down_on() {
        Some(p.pressed)
    } else if hovered {
        Some(crate::widgets::hover_fill(ui, p))
    } else {
        None
    }
}

/// The hand pointer when the control is enabled, and the focus ring around `rect` while
/// it has keyboard focus. Paints through `ui.painter()` so the ring is not clipped.
fn finish(ui: &Ui, resp: Response, rect: Rect, radius: CornerRadius, enabled: bool) -> Response {
    crate::widgets::paint_focus_ring(ui, rect, radius, &resp);
    crate::widgets::with_pointer(resp, enabled && ui.is_enabled())
}

fn sense(enabled: bool) -> Sense {
    if enabled {
        Sense::click()
    } else {
        Sense::hover()
    }
}

/// A small ▾.
pub fn chevron(p: &Painter, c: Pos2, s: f32, col: Color32) {
    let stroke = Stroke::new(1.2, col);
    p.line_segment(
        [pos2(c.x - s, c.y - s * 0.5), pos2(c.x, c.y + s * 0.5)],
        stroke,
    );
    p.line_segment(
        [pos2(c.x, c.y + s * 0.5), pos2(c.x + s, c.y - s * 0.5)],
        stroke,
    );
}

/// Split a label over two lines near its middle word break, as large buttons do.
pub fn wrap_label(label: &str) -> Vec<&str> {
    let words: Vec<&str> = label.split(' ').collect();
    if words.len() >= 2 && label.chars().count() > 8 {
        let mut best = 1;
        let mut best_diff = usize::MAX;
        for k in 1..words.len() {
            let a: usize = words.iter().take(k).map(|w| w.chars().count() + 1).sum();
            let b: usize = words.iter().skip(k).map(|w| w.chars().count() + 1).sum();
            let d = a.abs_diff(b);
            if d < best_diff {
                best_diff = d;
                best = k;
            }
        }
        let split_at = words
            .iter()
            .take(best)
            .map(|w| w.len() + 1)
            .sum::<usize>()
            .saturating_sub(1);
        if let (Some(a), Some(b)) = (label.get(..split_at), label.get(split_at + 1..)) {
            return vec![a, b];
        }
    }
    vec![label]
}

/// A large button: icon over a one- or two-line label. With `split`, the top
/// (icon) half runs the main action and the bottom (label + ▾) half opens the
/// menu.
pub fn large(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    enabled: bool,
    split: bool,
    selected: bool,
) -> (Response, Option<Response>) {
    large_sized(ui, icon, label, enabled, split, selected, CONTROLS_H)
}

/// Lay out a one- or two-line ribbon button label using the font's real glyph
/// bounds for the active script so tall scripts never touch between lines.
/// English (`Inter`) keeps the font's default row height unchanged.
pub(crate) fn large_label_galley(
    ctx: &egui::Context,
    lines: &[&str],
    size: f32,
    color: Color32,
    halign: egui::Align,
) -> std::sync::Arc<egui::Galley> {
    let font_id = FontId::proportional(size);
    ctx.fonts_mut(|f| {
        let line_height = if lines.len() >= 2 {
            let base_row_h = f.row_height(&font_id);
            let mut max_ink_h = 0.0_f32;
            let mut bounds: Vec<Rect> = Vec::with_capacity(lines.len());
            for line in lines {
                let g = f.layout_no_wrap((*line).to_owned(), font_id.clone(), color);
                let mb = g.mesh_bounds;
                if mb.is_positive() && mb.is_finite() {
                    max_ink_h = max_ink_h.max(mb.height());
                    bounds.push(mb);
                } else {
                    bounds.push(g.rect);
                }
            }
            let mut needed = max_ink_h + 2.0;
            for pair in bounds.windows(2) {
                let span = pair[0].max.y - pair[1].min.y + 2.0;
                if span.is_finite() {
                    needed = needed.max(span);
                }
            }
            if needed > base_row_h {
                Some(needed.ceil())
            } else {
                None
            }
        } else {
            None
        };
        let mut job = egui::text::LayoutJob::single_section(
            lines.join("\n"),
            egui::TextFormat {
                font_id,
                color,
                line_height,
                ..Default::default()
            },
        );
        job.halign = halign;
        f.layout_job(job)
    })
}

/// [`large`] with an explicit group control-area height (measured from the active font).
pub fn large_sized(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    enabled: bool,
    split: bool,
    selected: bool,
    controls_h: f32,
) -> (Response, Option<Response>) {
    let p = palette(ui.ctx());
    let lines = wrap_label(label);
    let text_w = lines
        .iter()
        .map(|l| text_width(ui, l, LABEL_SIZE))
        .fold(0.0_f32, f32::max);
    let col = if enabled { p.text } else { p.text_disabled };
    let galley = large_label_galley(ui.ctx(), &lines, LABEL_SIZE, col, egui::Align::Center);
    let galley_h = galley.size().y;
    let btn_h = (controls_h - 2.0).max(CONTROLS_H - 2.0);

    if !split {
        let w = (text_w + 10.0).max(44.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(w, btn_h), sense(enabled));
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
        let painter = ui.painter_at(rect.expand(1.0));
        let radius = CornerRadius::same(coursecraft_render::RADIUS_MD as u8);
        if let Some(c) = fill(ui, &resp, selected, &p) {
            painter.rect_filled(rect, radius, c);
        }
        paint_icon(
            &painter,
            pos2(rect.center().x, rect.min.y + 18.0),
            icon,
            LARGE_ICON,
            col,
        );
        let text_y = (rect.min.y + 37.0).min((rect.max.y - galley_h - 1.0).max(rect.min.y + 34.0));
        painter.galley(pos2(rect.center().x, text_y), galley, col);
        let resp = finish(ui, resp, rect, radius, enabled);
        return (resp, None);
    }

    let line2_w = if lines.len() >= 2 {
        text_width(ui, lines[1], LABEL_SIZE)
    } else {
        0.0
    };
    let w = (text_w + 10.0)
        .max(if lines.len() >= 2 {
            line2_w + 28.0
        } else {
            0.0
        })
        .max(44.0);
    let (rect, outer) = ui.allocate_exact_size(vec2(w, btn_h), Sense::hover());
    let split_y = rect.min.y + 34.0;
    let main_rect = Rect::from_min_max(rect.min, pos2(rect.max.x, split_y));
    let arrow_rect = Rect::from_min_max(pos2(rect.min.x, split_y), rect.max);
    let main = ui.interact(main_rect, outer.id.with("main"), sense(enabled));
    main.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let arrow = ui.interact(arrow_rect, outer.id.with("arrow"), sense(enabled));
    arrow.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            enabled,
            craft_i18n::fmt(crate::tl!("{label} options"), &[("label", label)]),
        )
    });

    let painter = ui.painter_at(rect.expand(1.0));
    let r = coursecraft_render::RADIUS_MD as u8;
    let top_radius = CornerRadius {
        nw: r,
        ne: r,
        sw: 0,
        se: 0,
    };
    let bot_radius = CornerRadius {
        nw: 0,
        ne: 0,
        sw: r,
        se: r,
    };
    if let Some(c) = fill(ui, &main, selected, &p) {
        painter.rect_filled(main_rect, top_radius, c);
    }
    if let Some(c) = fill(ui, &arrow, false, &p) {
        painter.rect_filled(arrow_rect, bot_radius, c);
    }
    if enabled && ui.is_enabled() && (main.hovered() || arrow.hovered()) {
        painter.line_segment(
            [pos2(rect.min.x, split_y), pos2(rect.max.x, split_y)],
            Stroke::new(1.0, p.border),
        );
    }
    paint_icon(
        &painter,
        pos2(rect.center().x, rect.min.y + 17.5),
        icon,
        LARGE_ICON,
        col,
    );
    let text_center = rect.center().x;
    let text_y = (rect.min.y + 36.0).min((rect.max.y - galley_h - 1.0).max(rect.min.y + 34.0));
    painter.galley(pos2(text_center, text_y), galley, col);
    if lines.len() >= 2 {
        let dir = crate::i18n::forward();
        let chevron_x = text_center + dir * (line2_w * 0.5 + 9.0);
        let chevron_y = (text_y + galley_h * 0.75).min(rect.max.y - 4.0);
        chevron(&painter, pos2(chevron_x, chevron_y), 3.0, col);
    } else {
        let chevron_y = (text_y + galley_h + 6.0)
            .max(rect.min.y + 56.0)
            .min(rect.max.y - 4.0);
        chevron(&painter, pos2(text_center, chevron_y), 3.0, col);
    }
    let main = finish(ui, main, main_rect, top_radius, enabled);
    let arrow = finish(ui, arrow, arrow_rect, bot_radius, enabled);
    (main, Some(arrow))
}

/// A small control's icon at `center`: painted by `paint`, or the glyph.
fn paint_look(
    painter: &Painter,
    center: Pos2,
    icon: Icon,
    paint: Option<IconPainter<'_>>,
    color: Color32,
) {
    match paint {
        Some(paint) => paint(
            painter,
            Rect::from_center_size(center, vec2(SMALL_ICON, SMALL_ICON)),
            color,
        ),
        None => paint_icon(painter, center, icon, SMALL_ICON, color),
    }
}

/// Paints a custom icon in its rect, in the given colour.
pub type IconPainter<'a> = &'a dyn Fn(&Painter, Rect, Color32);

/// Extras a [`small`] button can show: a painted icon in place of the glyph, and a
/// colour bar under the icon (the colour the main part applies).
#[derive(Default, Clone, Copy)]
pub struct SmallLook<'a> {
    /// Paints the icon in its 16 px rect, in the given colour.
    pub paint: Option<IconPainter<'a>>,
    pub bar: Option<Color32>,
    /// The ▾ works although the main part is off.
    pub menu_on: bool,
}

/// A small button: icon and label in one row, optionally with a ▾.
pub fn small(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    enabled: bool,
    selected: bool,
    split: bool,
) -> (Response, Option<Response>) {
    small_with(
        ui,
        icon,
        label,
        (enabled, selected, split),
        SmallLook::default(),
    )
}

/// A [`small`] button with a [`SmallLook`]; `state` is (enabled, selected, split).
pub fn small_with(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    state: (bool, bool, bool),
    look: SmallLook<'_>,
) -> (Response, Option<Response>) {
    small_with_height(ui, icon, label, state, look, SMALL_H)
}

/// Exact width of a [`small`] button for `label` and `split`.
pub fn small_width(ui: &Ui, label: &str, split: bool) -> f32 {
    let arrow_w = if split { SMALL_SPLIT_ARROW_W } else { 0.0 };
    24.0 + text_width(ui, label, SMALL_LABEL_SIZE) + 6.0 + arrow_w
}

/// [`small_with`] with an explicit row height (measured from the active font).
pub fn small_with_height(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    state: (bool, bool, bool),
    look: SmallLook<'_>,
    small_h: f32,
) -> (Response, Option<Response>) {
    let (enabled, selected, split) = state;
    let rtl = crate::i18n::is_rtl();
    let p = palette(ui.ctx());
    let arrow_w = if split { SMALL_SPLIT_ARROW_W } else { 0.0 };
    let w = small_width(ui, label, split);
    let (rect, outer) = ui.allocate_exact_size(vec2(w, small_h), Sense::hover());
    let main_rect = if rtl {
        Rect::from_min_max(pos2(rect.min.x + arrow_w, rect.min.y), rect.max)
    } else {
        Rect::from_min_max(rect.min, pos2(rect.max.x - arrow_w, rect.max.y))
    };
    let main = ui.interact(main_rect, outer.id.with("main"), sense(enabled));
    main.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let arrow = split.then(|| {
        let r = if rtl {
            Rect::from_min_max(rect.min, pos2(rect.min.x + arrow_w, rect.max.y))
        } else {
            Rect::from_min_max(pos2(rect.max.x - arrow_w, rect.min.y), rect.max)
        };
        let on = enabled || look.menu_on;
        let a = ui.interact(r, outer.id.with("arrow"), sense(on));
        a.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                on,
                craft_i18n::fmt(crate::tl!("{label} options"), &[("label", label)]),
            )
        });
        a
    });
    let painter = ui.painter_at(rect);
    let r = coursecraft_render::RADIUS_SM as u8;
    let main_radius = if split {
        if rtl {
            CornerRadius {
                nw: 0,
                ne: r,
                sw: 0,
                se: r,
            }
        } else {
            CornerRadius {
                nw: r,
                ne: 0,
                sw: r,
                se: 0,
            }
        }
    } else {
        CornerRadius::same(r)
    };
    let arrow_radius = if rtl {
        CornerRadius {
            nw: r,
            ne: 0,
            sw: r,
            se: 0,
        }
    } else {
        CornerRadius {
            nw: 0,
            ne: r,
            sw: 0,
            se: r,
        }
    };
    if let Some(c) = fill(ui, &main, selected, &p) {
        painter.rect_filled(main_rect, main_radius, c);
    }
    if let Some(a) = &arrow
        && let Some(c) = fill(ui, a, false, &p)
    {
        painter.rect_filled(a.rect, arrow_radius, c);
    }
    if let Some(a) = &arrow
        && enabled
        && ui.is_enabled()
        && (main.hovered() || a.hovered())
    {
        let x = if rtl {
            main_rect.min.x
        } else {
            main_rect.max.x
        };
        painter.line_segment(
            [pos2(x, rect.min.y + 2.0), pos2(x, rect.max.y - 2.0)],
            Stroke::new(1.0, p.border),
        );
    }
    let col = if enabled { p.text } else { p.text_disabled };
    let icon_x = if rtl {
        rect.max.x - 12.0
    } else {
        rect.min.x + 12.0
    };
    let icon_at = if look.bar.is_some() {
        pos2(icon_x, rect.center().y - 2.0)
    } else {
        pos2(icon_x, rect.center().y)
    };
    paint_look(&painter, icon_at, icon, look.paint, col);
    if let Some(color) = look.bar {
        let color = if enabled {
            color
        } else {
            color.gamma_multiply(0.4)
        };
        let bar_rect = if rtl {
            Rect::from_min_max(
                pos2(rect.max.x - 20.0, rect.max.y - 5.0),
                pos2(rect.max.x - 4.0, rect.max.y - 2.0),
            )
        } else {
            Rect::from_min_max(
                pos2(rect.min.x + 4.0, rect.max.y - 5.0),
                pos2(rect.min.x + 20.0, rect.max.y - 2.0),
            )
        };
        painter.rect_filled(bar_rect, CornerRadius::same(1), color);
        painter.rect_stroke(
            bar_rect,
            CornerRadius::same(1),
            Stroke::new(1.0, p.border),
            egui::StrokeKind::Outside,
        );
    }
    if rtl {
        painter.text(
            pos2(rect.max.x - 24.0, rect.center().y),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(SMALL_LABEL_SIZE),
            col,
        );
    } else {
        painter.text(
            pos2(rect.min.x + 24.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(SMALL_LABEL_SIZE),
            col,
        );
    }
    if split {
        let cx = if rtl {
            rect.min.x + arrow_w * 0.5
        } else {
            rect.max.x - arrow_w * 0.5
        };
        chevron(&painter, pos2(cx, rect.center().y), 2.8, p.text_secondary);
    }
    let main = finish(ui, main, main_rect, main_radius, enabled);
    let arrow = arrow.map(|a| {
        let r = a.rect;
        finish(ui, a, r, arrow_radius, enabled || look.menu_on)
    });
    (main, arrow)
}

/// A square icon toggle (Bold, Align Left…), named by `name` for screen readers.
pub fn toggle(ui: &mut Ui, icon: Icon, name: &str, enabled: bool, on: bool) -> Response {
    toggle_height(ui, icon, name, enabled, on, SMALL_H)
}

/// [`toggle`] with an explicit row height.
pub fn toggle_height(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    enabled: bool,
    on: bool,
    small_h: f32,
) -> Response {
    toggle_with_height(ui, icon, name, enabled, on, None, small_h)
}

/// A [`toggle`] whose icon can be painted in place of the glyph.
pub fn toggle_with(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    enabled: bool,
    on: bool,
    paint: Option<IconPainter<'_>>,
) -> Response {
    toggle_with_height(ui, icon, name, enabled, on, paint, SMALL_H)
}

/// [`toggle_with`] with an explicit row height.
pub fn toggle_with_height(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    enabled: bool,
    on: bool,
    paint: Option<IconPainter<'_>>,
    small_h: f32,
) -> Response {
    let p = palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(24.0, small_h), sense(enabled));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on, name));
    let painter = ui.painter_at(rect);
    let radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
    if let Some(c) = fill(ui, &resp, on, &p) {
        painter.rect_filled(rect, radius, c);
    }
    let col = if enabled { p.text } else { p.text_disabled };
    paint_look(&painter, rect.center(), icon, paint, col);
    finish(ui, resp, rect, radius, enabled)
}

/// An icon toggle with a ▾ strip: the main part toggles, the strip opens a menu.
pub fn toggle_split(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    enabled: bool,
    on: bool,
) -> (Response, Response) {
    toggle_split_bar(ui, icon, name, enabled, on, SmallLook::default())
}

/// A [`toggle_split`] with a thin bar under the icon showing the colour the main part applies.
pub fn toggle_split_bar(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    enabled: bool,
    on: bool,
    look: SmallLook<'_>,
) -> (Response, Response) {
    toggle_split_bar_height(ui, icon, name, enabled, on, look, SMALL_H)
}

/// [`toggle_split_bar`] with an explicit row height.
pub fn toggle_split_bar_height(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    enabled: bool,
    on: bool,
    look: SmallLook<'_>,
    small_h: f32,
) -> (Response, Response) {
    let bar = look.bar;
    let p = palette(ui.ctx());
    let rtl = crate::i18n::is_rtl();
    let arrow_w = SMALL_SPLIT_ARROW_W;
    let (rect, outer) = ui.allocate_exact_size(vec2(24.0 + arrow_w, small_h), Sense::hover());
    let (main_rect, arrow_rect) = if rtl {
        (
            Rect::from_min_max(pos2(rect.min.x + arrow_w, rect.min.y), rect.max),
            Rect::from_min_max(rect.min, pos2(rect.min.x + arrow_w, rect.max.y)),
        )
    } else {
        (
            Rect::from_min_max(rect.min, pos2(rect.max.x - arrow_w, rect.max.y)),
            Rect::from_min_max(pos2(rect.max.x - arrow_w, rect.min.y), rect.max),
        )
    };
    let main = ui.interact(main_rect, outer.id.with("main"), sense(enabled));
    main.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on, name));
    let menu_on = enabled || look.menu_on;
    let arrow = ui.interact(arrow_rect, outer.id.with("arrow"), sense(menu_on));
    arrow.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            menu_on,
            craft_i18n::fmt(crate::tl!("{label} options"), &[("label", name)]),
        )
    });
    let painter = ui.painter_at(rect);
    let r = coursecraft_render::RADIUS_SM as u8;
    let (main_radius, arrow_radius) = if rtl {
        (
            CornerRadius {
                nw: 0,
                ne: r,
                sw: 0,
                se: r,
            },
            CornerRadius {
                nw: r,
                ne: 0,
                sw: r,
                se: 0,
            },
        )
    } else {
        (
            CornerRadius {
                nw: r,
                ne: 0,
                sw: r,
                se: 0,
            },
            CornerRadius {
                nw: 0,
                ne: r,
                sw: 0,
                se: r,
            },
        )
    };
    if let Some(c) = fill(ui, &main, on, &p) {
        painter.rect_filled(main_rect, main_radius, c);
    }
    if let Some(c) = fill(ui, &arrow, false, &p) {
        painter.rect_filled(arrow_rect, arrow_radius, c);
    }
    if enabled && ui.is_enabled() && (main.hovered() || arrow.hovered()) {
        let x = if rtl {
            main_rect.min.x
        } else {
            main_rect.max.x
        };
        painter.line_segment(
            [pos2(x, rect.min.y + 2.0), pos2(x, rect.max.y - 2.0)],
            Stroke::new(1.0, p.border),
        );
    }
    let col = if enabled { p.text } else { p.text_disabled };
    let icon_at = if bar.is_some() {
        main_rect.center() - vec2(0.0, 2.0)
    } else {
        main_rect.center()
    };
    paint_look(&painter, icon_at, icon, look.paint, col);
    if let Some(color) = bar {
        let color = if enabled {
            color
        } else {
            color.gamma_multiply(0.4)
        };
        let bar_rect = Rect::from_min_max(
            pos2(main_rect.min.x + 4.0, main_rect.max.y - 5.0),
            pos2(main_rect.max.x - 4.0, main_rect.max.y - 2.0),
        );
        painter.rect_filled(bar_rect, CornerRadius::same(1), color);
        painter.rect_stroke(
            bar_rect,
            CornerRadius::same(1),
            Stroke::new(1.0, p.border),
            egui::StrokeKind::Outside,
        );
    }
    chevron(
        &painter,
        pos2(arrow_rect.center().x, rect.center().y),
        2.4,
        p.text_secondary,
    );
    let main = finish(ui, main, main_rect, main_radius, enabled);
    let arrow = finish(ui, arrow, arrow_rect, arrow_radius, menu_on);
    (main, arrow)
}

/// A text field with a ▾ (font family, size) showing `text`, also reporting
/// whether the text was truncated with an ellipsis.
pub fn combo_field_with_elide(
    ui: &mut Ui,
    name: &str,
    text: &str,
    width: f32,
    enabled: bool,
) -> (Response, bool) {
    let p = palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(width, SMALL_H), sense(enabled));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, enabled, name));
    let painter = ui.painter_at(rect);
    let radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
    painter.rect_filled(rect.shrink(1.0), radius, p.input);
    // The border turns `border_strong` under the pointer, like a text field.
    let border = if enabled && ui.is_enabled() && resp.hovered() {
        p.border_strong
    } else {
        p.border
    };
    painter.rect_stroke(
        rect.shrink(1.0),
        radius,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let col = if enabled { p.text } else { p.text_disabled };
    let text_max_w = (rect.width() - 22.0).max(8.0);
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat {
            font_id: FontId::proportional(SMALL_LABEL_SIZE),
            color: col,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: text_max_w,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = painter.layout_job(job);
    let elided = galley.elided;
    let rtl = crate::i18n::is_rtl();
    let (text_x, chevron_x) = if rtl {
        (rect.max.x - 6.0 - galley.size().x, rect.min.x + 8.0)
    } else {
        (rect.min.x + 6.0, rect.max.x - 8.0)
    };
    painter.galley(
        pos2(text_x, rect.center().y - galley.size().y * 0.5),
        galley,
        col,
    );
    chevron(
        &painter,
        pos2(chevron_x, rect.center().y),
        2.8,
        p.text_secondary,
    );
    (finish(ui, resp, rect.shrink(1.0), radius, enabled), elided)
}

/// A text field with a ▾ (font family, size) showing `text`.
pub fn combo_field(ui: &mut Ui, name: &str, text: &str, width: f32, enabled: bool) -> Response {
    combo_field_with_elide(ui, name, text, width, enabled).0
}

/// A field to type in with a ▾ beside it, drawn like [`combo_field`]. Returns the text field
/// and the ▾.
pub fn combo_edit(
    ui: &mut Ui,
    name: &str,
    text: &mut String,
    width: f32,
    enabled: bool,
) -> (Response, Response) {
    let p = palette(ui.ctx());
    let rtl = crate::i18n::is_rtl();
    let (rect, outer) = ui.allocate_exact_size(vec2(width, SMALL_H), Sense::hover());
    let (field_rect, arrow_rect) = if rtl {
        let split = rect.min.x + 16.0;
        (
            // The text starts clear of the frame.
            Rect::from_min_max(pos2(split, rect.min.y), pos2(rect.max.x - 6.0, rect.max.y)),
            Rect::from_min_max(rect.min, pos2(split, rect.max.y)),
        )
    } else {
        let split = rect.max.x - 16.0;
        // The text starts clear of the frame.
        (
            Rect::from_min_max(pos2(rect.min.x + 6.0, rect.min.y), pos2(split, rect.max.y)),
            Rect::from_min_max(pos2(split, rect.min.y), rect.max),
        )
    };
    let radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
    ui.painter().rect_filled(rect.shrink(1.0), radius, p.input);
    let col = if enabled { p.text } else { p.text_disabled };
    // A child of its own: the space was allocated above, and a scope would move the cursor
    // back to the field's right edge, under the next control.
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("combo-edit", name))
            .max_rect(field_rect),
    );
    let field = child
        .add_enabled_ui(enabled, |ui| {
            crate::widgets::text_field_bare_sized(
                ui,
                field_rect.size(),
                egui::TextEdit::singleline(text)
                    .id(outer.id.with("field"))
                    .frame(egui::Frame::NONE)
                    .font(FontId::proportional(SMALL_LABEL_SIZE))
                    .text_color(col)
                    .align(crate::i18n::text_edit_align())
                    .margin(egui::Margin::ZERO),
            )
        })
        .inner;
    field.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, enabled, name));
    // `scope_builder` above advances the parent cursor to `field_rect`, which
    // stops short of `arrow_rect`; restore the cursor past the full control rect.
    ui.advance_cursor_after_rect(rect);
    let arrow = ui.interact(arrow_rect, outer.id.with("arrow"), sense(enabled));
    arrow.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            enabled,
            craft_i18n::fmt(crate::tl!("{label} options"), &[("label", name)]),
        )
    });
    let hot = enabled && ui.is_enabled() && (field.hovered() || arrow.hovered());
    ui.painter().rect_stroke(
        rect.shrink(1.0),
        radius,
        Stroke::new(1.0, if hot { p.border_strong } else { p.border }),
        egui::StrokeKind::Inside,
    );
    crate::widgets::paint_focus_ring(ui, rect, radius, &field);
    chevron(
        ui.painter(),
        pos2(
            if rtl {
                rect.min.x + 8.0
            } else {
                rect.max.x - 8.0
            },
            rect.center().y,
        ),
        2.8,
        p.text_secondary,
    );
    let arrow = finish(ui, arrow, arrow_rect, radius, enabled);
    (field, arrow)
}

/// Give the number fields the height of one ribbon row, so the fields and labels of a row
/// stand on one line.
pub fn field_spacing(ui: &mut Ui) {
    let spacing = ui.spacing_mut();
    spacing.interact_size.y = SMALL_H;
    spacing.button_padding.y = 1.0;
}

/// The ↘ launcher at the right of a group caption.
pub fn launcher(ui: &mut Ui, rect: Rect, name: &str, enabled: bool) -> Response {
    let p = palette(ui.ctx());
    let resp = ui.interact(rect, ui.scope_id().with(("launcher", name)), sense(enabled));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    let radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
    if let Some(c) = fill(ui, &resp, false, &p) {
        ui.painter().rect_filled(rect, radius, c);
    }
    let col = if !enabled {
        p.text_disabled
    } else if resp.hovered() && ui.is_enabled() {
        p.text
    } else {
        p.text_secondary
    };
    let r = rect.shrink(4.0);
    let stroke = Stroke::new(1.0, col);
    if crate::i18n::is_rtl() {
        ui.painter()
            .line_segment([r.right_top(), r.left_bottom()], stroke);
        ui.painter()
            .line_segment([r.left_bottom(), pos2(r.min.x + 4.0, r.max.y)], stroke);
        ui.painter()
            .line_segment([r.left_bottom(), pos2(r.min.x, r.max.y - 4.0)], stroke);
    } else {
        ui.painter()
            .line_segment([r.left_top(), r.right_bottom()], stroke);
        ui.painter()
            .line_segment([r.right_bottom(), pos2(r.max.x - 4.0, r.max.y)], stroke);
        ui.painter()
            .line_segment([r.right_bottom(), pos2(r.max.x, r.max.y - 4.0)], stroke);
    }
    finish(ui, resp, rect, radius, enabled)
}

/// The heading of a group of entries in a menu. A menu gets headings from about eight
/// entries on; the space above it parts the groups, without a line.
pub(crate) fn menu_heading(ui: &mut Ui, text: &str) {
    if ui.min_rect().height() > 1.0 {
        ui.add_space(coursecraft_render::SPACE_SM);
    }
    ui.label(coursecraft_render::small(text).strong());
}

/// One popup for both halves of a split control, anchored under the whole control.
/// `main_opens` makes a click on the main half open it too (a menu-only control).
pub fn split_popup<'a>(
    main: &'a Response,
    arrow: &'a Response,
    main_opens: bool,
) -> egui::Popup<'a> {
    let clicked = arrow.clicked() || (main_opens && main.clicked());
    let alt_down = (main.has_focus() || arrow.has_focus())
        && main.sense.senses_click()
        && main
            .ctx
            .input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown));
    let toggle = (clicked || alt_down).then_some(egui::SetOpenCommand::Toggle);
    egui::Popup::menu(main)
        .id(main.id.with("split-menu"))
        .anchor(main.rect.union(arrow.rect))
        .open_memory(toggle)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
}
