//! Floating tutorial card, target highlight, arrow drawing, and lesson list UI.

use coursecraft_render::{
    CONTROL_COMPACT, Icon, RADIUS_LG, RADIUS_MD, SIZE_BODY, SIZE_BODY_STRONG, SIZE_SMALL, palette,
    popover_shadow, theme_mode,
};
use egui::{
    Align2, Area, Color32, Context, CornerRadius, FontFamily, FontId, Id, Pos2, Rect, RichText,
    Sense, Stroke, Ui, Vec2, pos2, vec2,
};

use super::{LESSONS, Lesson};
use crate::{Editor, EditorRequest, dialog, i18n};

const CARD_WIDTH_DEFAULT: f32 = 300.0;
const CARD_WIDTH_BANNER_MAX: f32 = 760.0;
const CARD_MIN_WIDTH: f32 = 200.0;
const CARD_EST_HEIGHT: f32 = 148.0;
const SCREEN_PAD: f32 = 12.0;
const BANNER_PAD: f32 = 8.0;
const TARGET_GAP: f32 = 14.0;
const BANNER_GAP: f32 = 6.0;
const ARROW_SIZE: f32 = 8.0;
/// Top room reserved in Preview when a tutorial card must stay visible alongside it.
pub(crate) const PREVIEW_TUTORIAL_RESERVE: f32 = 116.0;

/// Side of the card where the pointer arrow sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrowSide {
    Top,
    Bottom,
    Left,
    Right,
    None,
}

/// Parameters for drawing one step card.
pub struct StepCardParams<'a> {
    pub lesson_title: &'a str,
    pub step_number: usize,
    pub total_steps: usize,
    pub text: &'a str,
    pub target_rect: Option<Rect>,
    pub avoid_rects: &'a [Rect],
    pub can_go_back: bool,
    pub is_reviewing_done: bool,
    /// Use `Order::Foreground` only when rendering alongside an expected `Foreground` modal (e.g. Preview);
    /// otherwise use `Order::Middle` so ribbon popups (`Order::Foreground`) always appear on top.
    pub above_foreground: bool,
}

/// User actions returned by the card.
#[derive(Debug, Clone, Copy, Default)]
pub struct CardAction {
    pub back: bool,
    pub skip: bool,
    pub close: bool,
    pub card_rect: Option<Rect>,
}

fn overlap_area(a: Rect, b: Rect) -> f32 {
    let inter = a.intersect(b);
    if inter.is_positive() {
        inter.width() * inter.height()
    } else {
        0.0
    }
}

fn clamp_pos(pos: Pos2, card_size: Vec2, screen: Rect) -> Pos2 {
    let min_x = screen.min.x + SCREEN_PAD;
    let max_x = (screen.max.x - card_size.x - SCREEN_PAD).max(min_x);
    let min_y = screen.min.y + SCREEN_PAD;
    let max_y = (screen.max.y - card_size.y - SCREEN_PAD).max(min_y);
    pos2(
        coursecraft_course::safe_clamp(pos.x, min_x, max_x),
        coursecraft_course::safe_clamp(pos.y, min_y, max_y),
    )
}

/// Choose a card position inside `screen` that avoids `target` and `avoid`.
#[must_use]
pub fn place_card(
    screen: Rect,
    card_size: Vec2,
    target: Option<Rect>,
    avoid: &[Rect],
    rtl: bool,
) -> (Pos2, ArrowSide) {
    let safe_bottom =
        (screen.max.y - crate::STATUS_BAR_HEIGHT - SCREEN_PAD).max(screen.min.y + SCREEN_PAD);
    let corner_trailing = if rtl {
        pos2(screen.min.x + SCREEN_PAD, safe_bottom - card_size.y)
    } else {
        pos2(
            screen.max.x - card_size.x - SCREEN_PAD,
            safe_bottom - card_size.y,
        )
    };
    let corner_leading = if rtl {
        pos2(
            screen.max.x - card_size.x - SCREEN_PAD,
            safe_bottom - card_size.y,
        )
    } else {
        pos2(screen.min.x + SCREEN_PAD, safe_bottom - card_size.y)
    };
    let top_trailing = if rtl {
        pos2(screen.min.x + SCREEN_PAD, screen.min.y + SCREEN_PAD + 40.0)
    } else {
        pos2(
            screen.max.x - card_size.x - SCREEN_PAD,
            screen.min.y + SCREEN_PAD + 40.0,
        )
    };
    let top_leading = if rtl {
        pos2(
            screen.max.x - card_size.x - SCREEN_PAD,
            screen.min.y + SCREEN_PAD + 40.0,
        )
    } else {
        pos2(screen.min.x + SCREEN_PAD, screen.min.y + SCREEN_PAD + 40.0)
    };

    let Some(t) = target else {
        let fallbacks = [corner_trailing, corner_leading, top_trailing, top_leading];
        let mut best = (clamp_pos(corner_trailing, card_size, screen), f32::INFINITY);
        for raw in fallbacks {
            let p = clamp_pos(raw, card_size, screen);
            let r = Rect::from_min_size(p, card_size);
            let ov: f32 = avoid.iter().map(|a| overlap_area(r, *a)).sum();
            if ov < best.1 {
                best = (p, ov);
            }
        }
        return (best.0, ArrowSide::None);
    };

    let align_x_start = if rtl { t.max.x - card_size.x } else { t.min.x };
    let align_x_center = t.center().x - card_size.x * 0.5;
    let align_y_center = t.center().y - card_size.y * 0.5;

    let candidates: [(Pos2, ArrowSide); 9] = [
        // Below target (preferred for ribbon buttons & tabs)
        (pos2(align_x_center, t.max.y + TARGET_GAP), ArrowSide::Top),
        (pos2(align_x_start, t.max.y + TARGET_GAP), ArrowSide::Top),
        // Trailing side of target (right in LTR, left in RTL)
        (
            if rtl {
                pos2(t.min.x - card_size.x - TARGET_GAP, align_y_center)
            } else {
                pos2(t.max.x + TARGET_GAP, align_y_center)
            },
            if rtl {
                ArrowSide::Right
            } else {
                ArrowSide::Left
            },
        ),
        // Leading side of target (left in LTR, right in RTL)
        (
            if rtl {
                pos2(t.max.x + TARGET_GAP, align_y_center)
            } else {
                pos2(t.min.x - card_size.x - TARGET_GAP, align_y_center)
            },
            if rtl {
                ArrowSide::Left
            } else {
                ArrowSide::Right
            },
        ),
        // Above target
        (
            pos2(align_x_center, t.min.y - card_size.y - TARGET_GAP),
            ArrowSide::Bottom,
        ),
        // Screen corner fallbacks
        (corner_trailing, ArrowSide::None),
        (corner_leading, ArrowSide::None),
        (top_trailing, ArrowSide::None),
        (top_leading, ArrowSide::None),
    ];

    let mut best_pos = clamp_pos(candidates[0].0, card_size, screen);
    let mut best_side = candidates[0].1;
    let mut best_score = (f32::INFINITY, f32::INFINITY);

    for (raw, side) in candidates {
        let p = clamp_pos(raw, card_size, screen);
        let r = Rect::from_min_size(p, card_size);
        let target_ov = overlap_area(r, t);
        let dialog_ov: f32 = avoid.iter().map(|a| overlap_area(r, *a)).sum();
        let total_ov = target_ov + dialog_ov;
        let dist = r.center().distance(t.center());
        let score = (total_ov, dist);
        if score < best_score {
            best_score = score;
            best_pos = p;
            best_side = side;
        }
    }

    // Only draw the caret when the card actually faces the target without overlapping it.
    let final_rect = Rect::from_min_size(best_pos, card_size);
    let verified_side = if final_rect.intersects(t) {
        ArrowSide::None
    } else if matches!(best_side, ArrowSide::Top) && final_rect.min.y >= t.max.y - 2.0 {
        ArrowSide::Top
    } else if matches!(best_side, ArrowSide::Bottom) && final_rect.max.y <= t.min.y + 2.0 {
        ArrowSide::Bottom
    } else if matches!(best_side, ArrowSide::Left) && final_rect.min.x >= t.max.x - 2.0 {
        ArrowSide::Left
    } else if matches!(best_side, ArrowSide::Right) && final_rect.max.x <= t.min.x + 2.0 {
        ArrowSide::Right
    } else {
        ArrowSide::None
    };

    (best_pos, verified_side)
}

fn card_width(screen: Rect) -> f32 {
    CARD_WIDTH_DEFAULT.min((screen.width() - SCREEN_PAD * 2.0).max(CARD_MIN_WIDTH))
}

fn card_height_id() -> Id {
    Id::unique("coursecraft_tutorial_card_height")
}

fn banner_height_id() -> Id {
    Id::unique("coursecraft_tutorial_banner_height")
}

/// Remove cached card measurement temp values when a tutorial closes.
pub(crate) fn clear_temp_state(ctx: &Context) {
    ctx.data_mut(|d| {
        d.remove::<(u16, usize, usize, f32)>(card_height_id());
        d.remove::<(u16, usize, usize, f32)>(banner_height_id());
        d.remove::<f32>(card_height_id());
    });
}

fn measure_wrapped_text_height(ctx: &Context, text: &str, max_width: f32) -> f32 {
    let wrap_w = max_width.max(120.0);
    ctx.fonts_mut(|fonts| {
        fonts
            .layout(
                text.to_owned(),
                FontId::proportional(SIZE_BODY),
                Color32::PLACEHOLDER,
                wrap_w,
            )
            .size()
            .y
    })
}

fn estimate_normal_height(ctx: &Context, width: f32, step_number: usize, text: &str) -> f32 {
    let key_w = width.round().clamp(0.0, f32::from(u16::MAX)) as u16;
    if let Some((w, step, len, h)) =
        ctx.data(|d| d.get_temp::<(u16, usize, usize, f32)>(card_height_id()))
        && w == key_w
        && step == step_number
        && len == text.len()
        && h.is_finite()
        && h > 0.0
    {
        return h;
    }
    let item_gap = ctx.global_style().spacing.item_spacing.y;
    let text_h = measure_wrapped_text_height(ctx, text, (width - 28.0).max(140.0));
    28.0 + 3.0 + 22.0 + 6.0 + text_h + 12.0 + CONTROL_COMPACT + 4.0 * item_gap
}

fn estimate_banner_height(ctx: &Context, width: f32, step_number: usize, text: &str) -> f32 {
    let key_w = width.round().clamp(0.0, f32::from(u16::MAX)) as u16;
    if let Some((w, step, len, h)) =
        ctx.data(|d| d.get_temp::<(u16, usize, usize, f32)>(banner_height_id()))
        && w == key_w
        && step == step_number
        && len == text.len()
        && h.is_finite()
        && h > 0.0
    {
        return h;
    }
    let text_h = measure_wrapped_text_height(ctx, text, (width - 20.0).max(140.0));
    20.0 + 3.0 + CONTROL_COMPACT.max(22.0) + 4.0 + text_h
}

fn total_obstacle_overlap(rect: Rect, target: Option<Rect>, avoid: &[Rect]) -> f32 {
    let target_ov = target.map_or(0.0, |t| overlap_area(rect, t));
    let avoid_ov: f32 = avoid.iter().map(|a| overlap_area(rect, *a)).sum();
    target_ov + avoid_ov
}

fn verify_arrow_side(card_rect: Rect, target: Option<Rect>, side: ArrowSide) -> ArrowSide {
    let Some(t) = target else {
        return ArrowSide::None;
    };
    if card_rect.intersects(t) {
        ArrowSide::None
    } else if matches!(side, ArrowSide::Top) && card_rect.min.y >= t.max.y - 2.0 {
        ArrowSide::Top
    } else if matches!(side, ArrowSide::Bottom) && card_rect.max.y <= t.min.y + 2.0 {
        ArrowSide::Bottom
    } else if matches!(side, ArrowSide::Left) && card_rect.min.x >= t.max.x - 2.0 {
        ArrowSide::Left
    } else if matches!(side, ArrowSide::Right) && card_rect.max.x <= t.min.x + 2.0 {
        ArrowSide::Right
    } else {
        ArrowSide::None
    }
}

struct CardLayout {
    pos: Pos2,
    width: f32,
    est_h: f32,
    arrow_side: ArrowSide,
    compact: bool,
}

fn choose_step_card_layout(
    ctx: &Context,
    screen: Rect,
    step_number: usize,
    text: &str,
    target: Option<Rect>,
    avoid: &[Rect],
    rtl: bool,
) -> CardLayout {
    let max_h = (screen.height() - BANNER_PAD * 2.0).max(64.0);
    let normal_w = card_width(screen);
    let normal_h = estimate_normal_height(ctx, normal_w, step_number, text).clamp(64.0, max_h);
    let (normal_pos, normal_arrow) =
        place_card(screen, vec2(normal_w, normal_h), target, avoid, rtl);
    let normal_rect = Rect::from_min_size(normal_pos, vec2(normal_w, normal_h));
    let normal_ov = total_obstacle_overlap(normal_rect, target, avoid);

    let mut best = CardLayout {
        pos: normal_pos,
        width: normal_w,
        est_h: normal_h,
        arrow_side: normal_arrow,
        compact: false,
    };
    if normal_ov <= 0.0 {
        return best;
    }

    let mut best_ov = normal_ov;
    let mut best_dist = target.map_or(0.0, |t| normal_rect.center().distance(t.center()));

    // Find the top and bottom obstacle edges so we can place a compact wide banner
    // in the free horizontal strip above or below an open dialog or Preview.
    let mut obs_min_y = f32::INFINITY;
    let mut obs_max_y = f32::NEG_INFINITY;
    for r in avoid.iter().copied().chain(target) {
        obs_min_y = obs_min_y.min(r.min.y);
        obs_max_y = obs_max_y.max(r.max.y);
    }

    let full_w = (screen.width() - BANNER_PAD * 2.0).max(CARD_MIN_WIDTH);
    let preferred_w = full_w.min(CARD_WIDTH_BANNER_MAX);
    let widths = if (full_w - preferred_w).abs() > 8.0 {
        [preferred_w, full_w]
    } else {
        [preferred_w, preferred_w]
    };

    for &banner_w in &widths {
        let banner_h = estimate_banner_height(ctx, banner_w, step_number, text).clamp(56.0, max_h);
        let min_x = screen.min.x + BANNER_PAD;
        let max_x = (screen.max.x - banner_w - BANNER_PAD).max(min_x);
        let center_x = target.map_or(screen.center().x, |t| t.center().x) - banner_w * 0.5;
        let x = coursecraft_course::safe_clamp(center_x, min_x, max_x);
        let min_y = screen.min.y + BANNER_PAD;
        let max_y = (screen.max.y - banner_h - BANNER_PAD).max(min_y);

        let mut candidates: Vec<(Pos2, ArrowSide)> = Vec::with_capacity(4);
        if obs_min_y.is_finite() {
            let y_above =
                coursecraft_course::safe_clamp(obs_min_y - BANNER_GAP - banner_h, min_y, max_y);
            candidates.push((pos2(x, y_above), ArrowSide::Bottom));
            candidates.push((pos2(x, min_y), ArrowSide::Bottom));
        }
        if obs_max_y.is_finite() {
            let y_below = coursecraft_course::safe_clamp(obs_max_y + BANNER_GAP, min_y, max_y);
            candidates.push((pos2(x, y_below), ArrowSide::Top));
        }
        let (placed_pos, placed_side) =
            place_card(screen, vec2(banner_w, banner_h), target, avoid, rtl);
        candidates.push((placed_pos, placed_side));

        for (pos, raw_side) in candidates {
            let rect = Rect::from_min_size(pos, vec2(banner_w, banner_h));
            let ov = total_obstacle_overlap(rect, target, avoid);
            let dist = target.map_or(0.0, |t| rect.center().distance(t.center()));
            if ov < best_ov - 0.5 || ((ov - best_ov).abs() <= 0.5 && dist < best_dist) {
                best_ov = ov;
                best_dist = dist;
                best = CardLayout {
                    pos,
                    width: banner_w,
                    est_h: banner_h,
                    arrow_side: verify_arrow_side(rect, target, raw_side),
                    compact: true,
                };
            }
        }
        if best_ov <= 0.0 {
            break;
        }
    }

    best
}

/// Draw the active tutorial step card and highlight ring around its target.
pub fn show_step_card(ctx: &Context, params: StepCardParams<'_>) -> CardAction {
    let p = palette(ctx);
    let mode = theme_mode(ctx);
    let screen = ctx.content_rect();
    let rtl = i18n::is_rtl();
    let layout = choose_step_card_layout(
        ctx,
        screen,
        params.step_number,
        params.text,
        params.target_rect,
        params.avoid_rects,
        rtl,
    );
    let width = layout.width;
    let est_h = layout.est_h;
    let card_pos = layout.pos;
    let arrow_side = layout.arrow_side;
    let compact = layout.compact;

    let order = if params.above_foreground {
        egui::Order::Foreground
    } else {
        egui::Order::Middle
    };

    if let Some(target) = params.target_rect {
        let painter = ctx.layer_painter(egui::LayerId::new(
            order,
            Id::unique("coursecraft_tutorial_highlight"),
        ));
        painter.rect_stroke(
            target.expand(3.0),
            CornerRadius::same(RADIUS_MD as u8),
            Stroke::new(2.5, p.accent),
            egui::StrokeKind::Outside,
        );
    }

    let mut action = CardAction::default();
    let step_label = i18n::translate_with(
        "Step {step} of {total}",
        &[
            ("step", &params.step_number.to_string()),
            ("total", &params.total_steps.to_string()),
        ],
    );
    let live_announcement = format!("{step_label}: {}", params.text);

    let inner_pad = if compact { 10.0 } else { 14.0 };
    let area_resp = Area::new(Id::unique("coursecraft_tutorial_card"))
        .order(order)
        .fade_in(false)
        .constrain_to(screen)
        .fixed_pos(card_pos)
        .show(ctx, |ui| {
            let frame = egui::Frame::NONE
                .fill(p.raised)
                .corner_radius(RADIUS_LG as u8)
                .stroke(Stroke::new(1.5, p.accent))
                .shadow(popover_shadow(mode))
                .inner_margin(inner_pad);

            let resp = frame.show(ui, |ui| {
                let inner_w = (width - inner_pad * 2.0).max(140.0);
                ui.set_width(inner_w);
                if rtl || compact {
                    ui.set_max_width(inner_w);
                }

                if compact {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    // Compact banner: header + actions share row 1 so the card fits cleanly
                    // above open dialogs and Preview on 900x600 and 1024x600 screens.
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), CONTROL_COMPACT.max(22.0)),
                        i18n::row_layout(),
                        |ui| {
                            ui.label(
                                RichText::new(&step_label)
                                    .size(SIZE_SMALL)
                                    .strong()
                                    .color(p.accent_text),
                            );
                            ui.with_layout(i18n::trailing_layout(), |ui| {
                                if crate::widgets::icon_button_enabled(
                                    ui,
                                    Icon::X,
                                    true,
                                    tl!("Close tutorial"),
                                )
                                .clicked()
                                {
                                    action.close = true;
                                }
                                let label = if params.is_reviewing_done {
                                    tl!("Next")
                                } else {
                                    tl!("Skip step")
                                };
                                if crate::quiet_button(ui, label, crate::QuietTone::Secondary, true)
                                    .clicked()
                                {
                                    action.skip = true;
                                }
                                if crate::quiet_button(
                                    ui,
                                    tl!("Back"),
                                    crate::QuietTone::Secondary,
                                    params.can_go_back,
                                )
                                .clicked()
                                {
                                    action.back = true;
                                }
                            });
                        },
                    );

                    let text_resp = ui.add(
                        egui::Label::new(RichText::new(params.text).size(SIZE_BODY).color(p.text))
                            .wrap(),
                    );
                    ctx.accesskit_node_builder(text_resp.id, |node| {
                        node.set_live(egui::accesskit::Live::Polite);
                        node.set_label(live_announcement.clone());
                    });
                } else {
                    // Header row: "Step x of y" + close button
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), 22.0),
                        i18n::row_layout(),
                        |ui| {
                            ui.label(
                                RichText::new(&step_label)
                                    .size(SIZE_SMALL)
                                    .strong()
                                    .color(p.accent_text),
                            );
                            ui.with_layout(i18n::trailing_layout(), |ui| {
                                let close_resp = crate::widgets::icon_button_enabled(
                                    ui,
                                    Icon::X,
                                    true,
                                    tl!("Close tutorial"),
                                );
                                if close_resp.clicked() {
                                    action.close = true;
                                }
                            });
                        },
                    );

                    ui.add_space(6.0);

                    // Step instruction text, announced politely to screen readers without stealing focus.
                    let text_resp = ui.add(
                        egui::Label::new(RichText::new(params.text).size(SIZE_BODY).color(p.text))
                            .wrap(),
                    );
                    ctx.accesskit_node_builder(text_resp.id, |node| {
                        node.set_live(egui::accesskit::Live::Polite);
                        node.set_label(live_announcement.clone());
                    });

                    ui.add_space(12.0);

                    // Actions: Back | Skip step (or Next when reviewing a completed step)
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), CONTROL_COMPACT),
                        i18n::row_layout(),
                        |ui| {
                            if crate::quiet_button(
                                ui,
                                tl!("Back"),
                                crate::QuietTone::Secondary,
                                params.can_go_back,
                            )
                            .clicked()
                            {
                                action.back = true;
                            }
                            ui.with_layout(i18n::trailing_layout(), |ui| {
                                let label = if params.is_reviewing_done {
                                    tl!("Next")
                                } else {
                                    tl!("Skip step")
                                };
                                if crate::quiet_button(ui, label, crate::QuietTone::Secondary, true)
                                    .clicked()
                                {
                                    action.skip = true;
                                }
                            });
                        },
                    );
                }
            });

            let actual_rect = resp.response.rect;
            // Draw the arrow after the frame using the actual card rect so it attaches
            // cleanly with no border line cutting across its base.
            if let Some(target) = params.target_rect {
                let verified = verify_arrow_side(actual_rect, Some(target), arrow_side);
                draw_arrow(ui, actual_rect, target, verified, p.raised, p.accent);
            }
            let key_w = width.round().clamp(0.0, f32::from(u16::MAX)) as u16;
            let cache_id = if compact {
                banner_height_id()
            } else {
                card_height_id()
            };
            ctx.data_mut(|d| {
                d.insert_temp(
                    cache_id,
                    (
                        key_w,
                        params.step_number,
                        params.text.len(),
                        actual_rect.height(),
                    ),
                );
            });
            if (actual_rect.height() - est_h).abs() > 1.0 {
                ctx.request_repaint();
            }
            actual_rect
        });

    action.card_rect = Some(area_resp.inner);
    let _ = params.lesson_title;
    action
}

/// Draw the lesson completion card.
///
/// `earned_checkmark` is true only when every step was really completed (none skipped).
pub fn show_complete_card(
    ctx: &Context,
    lesson: &Lesson,
    avoid: &[Rect],
    earned_checkmark: bool,
) -> CardAction {
    let p = palette(ctx);
    let mode = theme_mode(ctx);
    let screen = ctx.content_rect();
    let rtl = i18n::is_rtl();
    let width = card_width(screen);
    let est_h = ctx
        .data(|d| d.get_temp::<f32>(card_height_id()))
        .unwrap_or(CARD_EST_HEIGHT)
        .clamp(96.0, (screen.height() - SCREEN_PAD * 2.0).max(96.0));
    let (card_pos, _) = place_card(screen, vec2(width, est_h), None, avoid, rtl);

    let mut action = CardAction::default();
    let heading = tl!("Lesson complete");
    let body = i18n::translate_with(
        "You finished \"{lesson}\". This practice course stays open so you can keep exploring.",
        &[("lesson", tl!(lesson.title))],
    );

    let area_resp = Area::new(Id::unique("coursecraft_tutorial_card"))
        .order(egui::Order::Middle)
        .fade_in(false)
        .constrain_to(screen)
        .fixed_pos(card_pos)
        .show(ctx, |ui| {
            let frame = egui::Frame::NONE
                .fill(p.raised)
                .corner_radius(RADIUS_LG as u8)
                .stroke(Stroke::new(1.5, p.accent))
                .shadow(popover_shadow(mode))
                .inner_margin(14.0);

            let resp = frame.show(ui, |ui| {
                ui.set_width((width - 28.0).max(140.0));
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 22.0),
                    i18n::row_layout(),
                    |ui| {
                        if earned_checkmark {
                            ui.label(
                                RichText::new(Icon::CheckCircle.codepoint().to_string())
                                    .font(FontId::new(15.0, FontFamily::Name("phosphor".into())))
                                    .color(p.accent),
                            );
                        }
                        ui.label(
                            RichText::new(heading)
                                .size(SIZE_BODY_STRONG)
                                .strong()
                                .color(p.text),
                        );
                        ui.with_layout(i18n::trailing_layout(), |ui| {
                            if crate::widgets::icon_button_enabled(
                                ui,
                                Icon::X,
                                true,
                                tl!("Close tutorial"),
                            )
                            .clicked()
                            {
                                action.close = true;
                            }
                        });
                    },
                );
                ui.add_space(6.0);
                let text_resp = ui.add(
                    egui::Label::new(RichText::new(&body).size(SIZE_BODY).color(p.text)).wrap(),
                );
                ctx.accesskit_node_builder(text_resp.id, |node| {
                    node.set_live(egui::accesskit::Live::Polite);
                    node.set_label(format!("{heading}: {body}"));
                });
                ui.add_space(12.0);
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), CONTROL_COMPACT),
                    i18n::row_layout(),
                    |ui| {
                        if crate::quiet_button(ui, tl!("Back"), crate::QuietTone::Secondary, true)
                            .clicked()
                        {
                            action.back = true;
                        }
                        ui.with_layout(i18n::trailing_layout(), |ui| {
                            if crate::primary_button_sized(
                                ui,
                                RichText::new(tl!("Done")).size(SIZE_SMALL),
                                true,
                                "",
                                CONTROL_COMPACT,
                            )
                            .clicked()
                            {
                                action.close = true;
                            }
                        });
                    },
                );
            });
            let actual_h = resp.response.rect.height();
            ctx.data_mut(|d| {
                d.insert_temp(card_height_id(), actual_h);
            });
            if (actual_h - est_h).abs() > 1.0 {
                ctx.request_repaint();
            }
            resp.response.rect
        });

    action.card_rect = Some(area_resp.inner);
    action
}

fn draw_arrow(
    ui: &mut Ui,
    card_rect: Rect,
    target: Rect,
    side: ArrowSide,
    fill_color: Color32,
    stroke_color: Color32,
) {
    let painter = ui.painter();
    let pad = 20.0;
    match side {
        ArrowSide::Top => {
            let x = coursecraft_course::safe_clamp(
                target.center().x,
                card_rect.min.x + pad,
                (card_rect.max.x - pad).max(card_rect.min.x + pad),
            );
            let tip = pos2(x, card_rect.min.y - ARROW_SIZE);
            let left = pos2(x - ARROW_SIZE, card_rect.min.y + 1.0);
            let right = pos2(x + ARROW_SIZE, card_rect.min.y + 1.0);
            painter.add(egui::epaint::Shape::convex_polygon(
                vec![tip, right, left],
                fill_color,
                Stroke::NONE,
            ));
            painter.line_segment([left, tip], Stroke::new(1.5, stroke_color));
            painter.line_segment([tip, right], Stroke::new(1.5, stroke_color));
        }
        ArrowSide::Bottom => {
            let x = coursecraft_course::safe_clamp(
                target.center().x,
                card_rect.min.x + pad,
                (card_rect.max.x - pad).max(card_rect.min.x + pad),
            );
            let tip = pos2(x, card_rect.max.y + ARROW_SIZE);
            let left = pos2(x - ARROW_SIZE, card_rect.max.y - 1.0);
            let right = pos2(x + ARROW_SIZE, card_rect.max.y - 1.0);
            painter.add(egui::epaint::Shape::convex_polygon(
                vec![tip, left, right],
                fill_color,
                Stroke::NONE,
            ));
            painter.line_segment([left, tip], Stroke::new(1.5, stroke_color));
            painter.line_segment([tip, right], Stroke::new(1.5, stroke_color));
        }
        ArrowSide::Left => {
            let y = coursecraft_course::safe_clamp(
                target.center().y,
                card_rect.min.y + pad,
                (card_rect.max.y - pad).max(card_rect.min.y + pad),
            );
            let tip = pos2(card_rect.min.x - ARROW_SIZE, y);
            let top = pos2(card_rect.min.x + 1.0, y - ARROW_SIZE);
            let bottom = pos2(card_rect.min.x + 1.0, y + ARROW_SIZE);
            painter.add(egui::epaint::Shape::convex_polygon(
                vec![tip, top, bottom],
                fill_color,
                Stroke::NONE,
            ));
            painter.line_segment([top, tip], Stroke::new(1.5, stroke_color));
            painter.line_segment([tip, bottom], Stroke::new(1.5, stroke_color));
        }
        ArrowSide::Right => {
            let y = coursecraft_course::safe_clamp(
                target.center().y,
                card_rect.min.y + pad,
                (card_rect.max.y - pad).max(card_rect.min.y + pad),
            );
            let tip = pos2(card_rect.max.x + ARROW_SIZE, y);
            let top = pos2(card_rect.max.x - 1.0, y - ARROW_SIZE);
            let bottom = pos2(card_rect.max.x - 1.0, y + ARROW_SIZE);
            painter.add(egui::epaint::Shape::convex_polygon(
                vec![tip, bottom, top],
                fill_color,
                Stroke::NONE,
            ));
            painter.line_segment([top, tip], Stroke::new(1.5, stroke_color));
            painter.line_segment([tip, bottom], Stroke::new(1.5, stroke_color));
        }
        ArrowSide::None => {}
    }
}

/// Draw the list of guided tutorials (shared between the Start page and the Tutorials dialog).
/// Clicking a lesson pushes [`EditorRequest::StartTutorial`].
pub fn show_lesson_list(
    editor: &mut Editor,
    ui: &mut Ui,
    requests: &mut Vec<EditorRequest>,
) -> bool {
    let p = palette(ui.ctx());
    let rtl = i18n::is_rtl();
    let mut started = false;

    for lesson in LESSONS {
        let done = editor.ui.tutorials.is_completed(lesson.id);
        let title = tl!(lesson.title);
        let summary = tl!(lesson.summary);
        let minutes =
            i18n::translate_with("{minutes} min", &[("minutes", &lesson.minutes.to_string())]);
        let width = ui.available_width().max(180.0);
        let minutes_galley = ui.painter().layout_no_wrap(
            minutes.clone(),
            FontId::proportional(SIZE_SMALL),
            p.text_tertiary,
        );
        let text_pad_end = minutes_galley.size().x + 28.0;
        let text_max_w = (width - 44.0 - text_pad_end).max(60.0);
        let title_galley = ui.painter().layout(
            title.to_owned(),
            FontId::new(SIZE_BODY_STRONG, FontFamily::Proportional),
            p.text,
            text_max_w,
        );
        let summary_galley = ui.painter().layout(
            summary.to_owned(),
            FontId::proportional(SIZE_SMALL),
            p.text_secondary,
            text_max_w,
        );
        let row_h = (10.0 + title_galley.size().y + 4.0 + summary_galley.size().y + 10.0).max(56.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(width, row_h), Sense::click());
        let bg = if resp.is_pointer_button_down_on() {
            p.pressed
        } else if resp.hovered() {
            p.hover
        } else {
            p.input
        };
        let border = if resp.hovered() { p.accent } else { p.border };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_MD as u8), bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(RADIUS_MD as u8),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );

        let icon = if done {
            Icon::CheckCircle
        } else {
            Icon::PlayCircle
        };
        let icon_color = if done { p.accent } else { p.text_secondary };
        let icon_x = if rtl {
            rect.max.x - 24.0
        } else {
            rect.min.x + 24.0
        };
        ui.painter().text(
            pos2(icon_x, rect.center().y),
            Align2::CENTER_CENTER,
            icon.codepoint().to_string(),
            FontId::new(20.0, FontFamily::Name("phosphor".into())),
            icon_color,
        );

        let minutes_pos = if rtl {
            pos2(
                rect.min.x + 14.0,
                rect.center().y - minutes_galley.size().y * 0.5,
            )
        } else {
            pos2(
                rect.max.x - 14.0 - minutes_galley.size().x,
                rect.center().y - minutes_galley.size().y * 0.5,
            )
        };
        ui.painter()
            .galley(minutes_pos, minutes_galley, p.text_tertiary);

        let text_x = if rtl {
            rect.max.x - 44.0
        } else {
            rect.min.x + 44.0
        };
        let title_h = title_galley.size().y;
        let title_pos = if rtl {
            pos2(text_x - title_galley.size().x, rect.min.y + 10.0)
        } else {
            pos2(text_x, rect.min.y + 10.0)
        };
        ui.painter().galley(title_pos, title_galley, p.text);

        let summary_pos = if rtl {
            pos2(
                text_x - summary_galley.size().x,
                rect.min.y + 10.0 + title_h + 4.0,
            )
        } else {
            pos2(text_x, rect.min.y + 10.0 + title_h + 4.0)
        };
        ui.painter()
            .galley(summary_pos, summary_galley, p.text_secondary);

        let a11y_label = if done {
            i18n::translate_with(
                "{title}, {minutes}, done",
                &[("title", title), ("minutes", &minutes)],
            )
        } else {
            i18n::translate_with(
                "{title}, {minutes}",
                &[("title", title), ("minutes", &minutes)],
            )
        };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &a11y_label));
        crate::widgets::paint_focus_ring(ui, rect, CornerRadius::same(RADIUS_MD as u8), &resp);
        if crate::widgets::with_pointer(resp, true)
            .on_hover_text(summary)
            .clicked()
        {
            requests.push(EditorRequest::StartTutorial(lesson.id.to_owned()));
            started = true;
        }
        ui.add_space(6.0);
    }
    started
}

/// Show the Tutorials picker dialog opened from Help › Tutorials.
pub fn show_picker_dialog(editor: &mut Editor, ctx: &Context, requests: &mut Vec<EditorRequest>) {
    if !editor.ui.tutorials.show_picker {
        return;
    }
    let mut open = true;
    let mut close = false;
    dialog::Dialog::new(tl!("Tutorials"), Id::unique("tutorials_picker_dialog"))
        .open(&mut open)
        .width(dialog::DIALOG_MEDIUM)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                ui.label(
                    RichText::new(tl!(
                        "Each lesson opens a new practice course and walks you through the steps."
                    ))
                    .size(SIZE_BODY)
                    .color(palette(ui.ctx()).text_secondary),
                );
                ui.add_space(10.0);
                if show_lesson_list(editor, ui, requests) {
                    close = true;
                }
            });
            let clicked = dialog.actions(dialog::Actions::close());
            if clicked.is_some() {
                close = true;
            }
        });
    if !open || close {
        editor.ui.tutorials.show_picker = false;
    }
}
