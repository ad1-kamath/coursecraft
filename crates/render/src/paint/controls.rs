//! Interactive controls, inputs, answers, review marks, timers, meters, markers, scroll panels, and question boxes.

use coursecraft_course::{Align, MarkerIcon, MeterStyle, ScrollBar, TimerFormat, VAlign};
use egui::epaint::PathShape;
use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Rect, Stroke, StrokeKind, pos2,
    vec2,
};

use super::{apply_dim, paint_text};
use crate::compose::{ResolvedTextRun, ReviewMark, RowState, Visual};
use crate::icons::Icon;
use coursecraft_course::{Rgba, Theme, ThemeColorSlot, contrast_ratio};

#[derive(Clone, Copy)]
pub(crate) struct RowColors {
    pub fill: Color32,
    pub text: Color32,
    pub border: Color32,
    pub width: f32,
    pub indicator: Color32,
}

/// Fill of an answer box nobody is pointing at.
const RESTING_FILL: Color32 = Color32::from_rgb(247, 248, 250);

/// `ink`, or a colour that reads in a light box when `ink` does not.
pub(crate) fn box_ink(ink: Color32) -> Color32 {
    let legible = coursecraft_course::legible_ink(rgba(ink), rgba(RESTING_FILL));
    Color32::from_rgba_unmultiplied(legible.r, legible.g, legible.b, legible.a)
}

fn rgba(c: Color32) -> Rgba {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    Rgba { r, g, b, a }
}

/// `ink` when it has `minimum` contrast on `fill`, else the better of white and black.
pub(crate) fn readable(ink: Color32, fill: Color32, minimum: f64) -> Color32 {
    let ratio = |c| contrast_ratio(rgba(c), rgba(fill));
    if ink.a() == 255 && ratio(ink) >= minimum {
        ink
    } else if ratio(Color32::WHITE) >= ratio(Color32::BLACK) {
        Color32::WHITE
    } else {
        Color32::BLACK
    }
}

pub(crate) fn question_row_colors(
    theme: Option<&Theme>,
    state: RowState,
    dimmed: bool,
    op: f32,
) -> RowColors {
    use crate::color::parse_color;
    let bg = theme
        .and_then(|t| parse_color(&t.background))
        .unwrap_or(Color32::WHITE);
    let surface = theme
        .and_then(|t| parse_color(&t.effective_slot(ThemeColorSlot::Background2)))
        .unwrap_or(bg);
    let text = theme
        .and_then(|t| parse_color(&t.text))
        .unwrap_or(Color32::from_rgb(30, 41, 59));
    let accent = theme
        .and_then(|t| parse_color(&t.accent))
        .unwrap_or(Color32::from_rgb(37, 99, 235));
    let mix = |a: Color32, b: Color32, t: f32| {
        let blend = |x: u8, y: u8| (f32::from(x) * (1.0 - t) + f32::from(y) * t).round() as u8;
        Color32::from_rgb(
            blend(a.r(), b.r()),
            blend(a.g(), b.g()),
            blend(a.b(), b.b()),
        )
    };
    let base = mix(bg, surface, 0.15);
    // Existing boxed rows must retain their original resting pixels.
    let (fill, edge, width) = if state == RowState::default() {
        (RESTING_FILL, Color32::from_rgb(208, 212, 220), 1.0)
    } else {
        let tint = if state.pressed {
            0.26
        } else if state.hovered {
            0.16
        } else {
            0.09
        };
        let (fill, edge) = if state.locked {
            (
                mix(base, text, if state.selected { 0.14 } else { 0.07 }),
                mix(text, base, 0.35),
            )
        } else {
            (
                mix(base, accent, tint + if state.selected { 0.09 } else { 0.0 }),
                accent,
            )
        };
        let width = if state.selected {
            2.5
        } else if state.focused || (!state.locked && state.pressed) {
            2.0
        } else {
            1.5
        };
        (fill, readable(edge, fill, 3.0), width)
    };
    let ink = coursecraft_course::button_label_color(rgba(edge), None);
    let dim = |c| apply_dim(c, dimmed, op);
    RowColors {
        fill: dim(fill),
        text: dim(readable(text, fill, 4.5)),
        border: dim(edge),
        width,
        indicator: dim(readable(Color32::from_rgb(ink.r, ink.g, ink.b), edge, 4.5)),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_answer_visual(
    painter: &Painter,
    visual: &Visual,
    screen_rect: Rect,
    scale: f32,
    dimmed: bool,
    opacity: f32,
    theme: Option<&coursecraft_course::Theme>,
    colors: (Color32, Color32),
) {
    let (text_color, accent) = colors;
    let style = match visual {
        Visual::FillIn { answer_style, .. }
        | Visual::SequenceRow { answer_style, .. }
        | Visual::MatchRow { answer_style, .. }
        | Visual::WordBankText { answer_style, .. }
        | Visual::WordBankBlank { answer_style, .. }
        | Visual::WordBankWord { answer_style, .. } => answer_style.as_ref(),
        _ => None,
    };
    let text_color = style
        .and_then(|s| crate::color::parse_color(&s.color))
        .unwrap_or(text_color);
    let to_ink = |c: Rgba| Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a);
    let text_color = if let Visual::WordBankText { ink, .. } = visual {
        ink.map_or(text_color, to_ink)
    } else {
        // Resting answer boxes are light on every theme.
        to_ink(coursecraft_course::legible_ink(
            rgba(text_color),
            rgba(RESTING_FILL),
        ))
    };
    let state = match visual {
        Visual::FillIn { state, .. }
        | Visual::MatchRow { state, .. }
        | Visual::WordBankBlank { state, .. }
        | Visual::WordBankWord { state, .. }
        | Visual::SequenceRow { state, .. }
        | Visual::SequenceButton { state, .. } => *state,
        _ => RowState::default(),
    };
    let active = state != RowState::default();
    let mut row = question_row_colors(theme, state, dimmed, opacity);
    if matches!(visual, Visual::MatchRow { .. }) && state.selected {
        row.width = 2.0;
    }
    let label = |color| {
        if active {
            row.text
        } else {
            apply_dim(color, dimmed, opacity)
        }
    };
    let font = crate::font::question_label_font(painter.ctx(), theme, style, false, scale);
    let mark = match visual {
        Visual::FillIn { mark, .. }
        | Visual::SequenceRow { mark, .. }
        | Visual::WordBankBlank { mark, .. }
        | Visual::MatchRow { mark, .. } => *mark,
        _ => None,
    };
    let outline =
        mark.map(|mark| apply_dim(review_mark_color(painter.ctx(), mark), dimmed, opacity));
    match visual {
        Visual::FillIn {
            text,
            placeholder,
            multiline,
            ..
        } => {
            paint_question_box(painter, screen_rect, scale, row, outline);
            let shown = if text.is_empty() { placeholder } else { text };
            let color = if text.is_empty() {
                label(Color32::from_rgb(0x8A, 0x8A, 0x8A))
            } else {
                label(text_color)
            };
            if *multiline {
                let inset = 8.0 * scale;
                let x = screen_rect.min.x + inset;
                let width = (screen_rect.max.x - inset - x).max(0.0);
                let font_id = font.clone();
                let galley = crate::text_layout::layout_with_text_language(
                    painter,
                    shown.clone(),
                    font_id,
                    color,
                    width,
                );
                let clip = painter.with_clip_rect(screen_rect);
                clip.galley(pos2(x, screen_rect.min.y + inset), galley, color);
            } else {
                paint_inset_label(painter, screen_rect, scale, 8.0, shown, font, color);
            }
        }
        Visual::SequenceRow { text, .. } => {
            paint_question_box(painter, screen_rect, scale, row, outline);
            let color = label(text_color);
            let inset = screen_rect.shrink2(vec2(12.0 * scale, 0.0));
            let text_rect = Rect::from_min_max(
                inset.min,
                pos2((inset.max.x - 72.0 * scale).max(inset.min.x), inset.max.y),
            );
            paint_inset_label(painter, text_rect, scale, 0.0, text, font, color);
        }
        Visual::SequenceButton { up, enabled, .. } => {
            if active {
                paint_question_box(painter, screen_rect, scale, row, None);
            }
            let color = if active && *enabled {
                row.border
            } else if *enabled {
                apply_dim(accent, dimmed, opacity)
            } else {
                apply_dim(Color32::from_rgb(0xC8, 0xC8, 0xC8), dimmed, opacity)
            };
            paint_triangle(painter, screen_rect, *up, color);
        }
        Visual::MatchRow { left, value, .. } => {
            paint_question_box(painter, screen_rect, scale, row, outline);
            let color = label(text_color);
            let combo_w = screen_rect.width() * 0.46;
            let left_rect = Rect::from_min_max(
                screen_rect.min,
                pos2(
                    (screen_rect.max.x - combo_w - 12.0 * scale).max(screen_rect.min.x),
                    screen_rect.max.y,
                ),
            );
            paint_inset_label(painter, left_rect, scale, 12.0, left, font.clone(), color);
            let combo = Rect::from_min_size(
                pos2(
                    screen_rect.max.x - combo_w - 8.0 * scale,
                    screen_rect.min.y + 6.0 * scale,
                ),
                vec2(
                    combo_w.max(0.0),
                    (screen_rect.height() - 12.0 * scale).max(0.0),
                ),
            );
            painter.rect_filled(
                combo,
                CornerRadius::same((4.0 * scale).clamp(0.0, 255.0).round() as u8),
                if active {
                    row.fill
                } else {
                    apply_dim(Color32::WHITE, dimmed, opacity)
                },
            );
            painter.rect_stroke(
                combo,
                CornerRadius::same((4.0 * scale).clamp(0.0, 255.0).round() as u8),
                Stroke::new(
                    (row.width * scale).max(1.0),
                    if active {
                        row.border
                    } else {
                        apply_dim(Color32::from_rgb(0x5A, 0x5A, 0x5A), dimmed, opacity)
                    },
                ),
                StrokeKind::Inside,
            );
            paint_inset_label(painter, combo, scale, 8.0, value, font, color);
        }
        Visual::WordBankText { text, .. } => {
            let color = apply_dim(text_color, dimmed, opacity);
            paint_inset_label(painter, screen_rect, scale, 0.0, text, font, color);
        }
        Visual::WordBankBlank { word, .. } => {
            paint_question_box(painter, screen_rect, scale, row, outline);
            let (shown, empty) = match word {
                Some(word) => (word.as_str(), false),
                None => ("_____", true),
            };
            let color = if active {
                row.text
            } else if empty {
                apply_dim(Color32::from_rgb(0x8A, 0x8A, 0x8A), dimmed, opacity)
            } else {
                apply_dim(text_color, dimmed, opacity)
            };
            paint_inset_label(painter, screen_rect, scale, 10.0, shown, font, color);
        }
        Visual::WordBankWord { word, used, .. } => {
            paint_question_box(painter, screen_rect, scale, row, outline);
            let color = if active {
                row.text
            } else if *used {
                apply_dim(Color32::from_rgb(0x8A, 0x8A, 0x8A), dimmed, opacity)
            } else {
                apply_dim(text_color, dimmed, opacity)
            };
            paint_inset_label(painter, screen_rect, scale, 14.0, word, font, color);
        }
        Visual::CorrectAnswer { text } => {
            // On a light plate, so it reads on any slide.
            let color = apply_dim(box_ink(colors.0), dimmed, opacity);
            let inset = 12.0 * scale;
            let width = (screen_rect.width() - inset - 8.0 * scale).max(0.0);
            let rtl = crate::text_layout::text_language(painter.ctx())
                .as_deref()
                .and_then(coursecraft_course::normalize_language_tag)
                .as_deref()
                .is_some_and(coursecraft_course::language_is_right_to_left);
            // A long answer gets smaller rather than run over what is around it.
            let smallest = (9.0 * scale).max(1.0);
            let mut font_size = (22.0 * 0.85 * scale).max(1.0);
            let galley = loop {
                let galley = crate::text_layout::layout_with_text_language_rtl(
                    painter,
                    text.clone(),
                    crate::font::question_body_font(painter.ctx(), theme, font_size),
                    color,
                    width,
                    rtl,
                );
                if galley.size().y <= screen_rect.height() || font_size <= smallest {
                    break galley;
                }
                font_size = (font_size * 0.88).max(smallest);
            };
            let x = if rtl {
                screen_rect.max.x - inset - galley.size().x
            } else {
                screen_rect.min.x + inset
            };
            // Next to the row it belongs to, not in the middle of its room.
            let y = (screen_rect.center().y - galley.size().y * 0.5)
                .min(screen_rect.min.y + 4.0 * scale)
                .max(screen_rect.min.y);
            let plate = Rect::from_min_size(pos2(x, y), galley.size())
                .expand2(vec2(8.0 * scale, 2.0 * scale));
            painter.rect_filled(
                plate,
                CornerRadius::same((4.0 * scale).clamp(0.0, 255.0) as u8),
                apply_dim(RESTING_FILL, dimmed, opacity),
            );
            painter.galley(pos2(x, y), galley, color);
        }
        _ => {}
    }
    if state.selected
        && matches!(
            visual,
            Visual::WordBankBlank { .. } | Visual::WordBankWord { .. }
        )
    {
        paint_selection_bar(painter, screen_rect, scale, row.border);
    }
    paint_review_mark(painter, screen_rect, scale, mark, dimmed, opacity);
}

fn review_mark_color(ctx: &egui::Context, mark: ReviewMark) -> Color32 {
    let palette = crate::design::palette(ctx);
    match mark {
        ReviewMark::Correct | ReviewMark::MissedCorrect => palette.success,
        ReviewMark::Incorrect => palette.danger,
    }
}

/// The largest badge, however tall the field or item it marks.
const MAX_MARK_RADIUS: f32 = 17.0;

/// The filled badge at a row's right edge: a tick, a cross, or an outlined
/// tick for a missed correct answer.
pub(super) fn paint_review_mark(
    painter: &Painter,
    rect: Rect,
    scale: f32,
    mark: Option<ReviewMark>,
    dimmed: bool,
    opacity: f32,
) {
    let Some(mark) = mark else {
        return;
    };
    let radius = (rect.height() * 0.3).min(MAX_MARK_RADIUS * scale).max(0.0);
    if radius <= 0.0 {
        return;
    }
    let inset = 8.0 * scale;
    let center = pos2(
        (rect.max.x - inset - radius).max(rect.min.x),
        rect.center().y,
    );
    let color = apply_dim(review_mark_color(painter.ctx(), mark), dimmed, opacity);
    let icon_size = (radius * 1.2).max(1.0);
    let icon_font = FontId::new(icon_size, FontFamily::Name("phosphor".into()));
    match mark {
        ReviewMark::Correct => {
            painter.circle_filled(center, radius, color);
            painter.text(
                center,
                Align2::CENTER_CENTER,
                Icon::Check.codepoint().to_string(),
                icon_font,
                apply_dim(Color32::WHITE, dimmed, opacity),
            );
        }
        ReviewMark::Incorrect => {
            painter.circle_filled(center, radius, color);
            painter.text(
                center,
                Align2::CENTER_CENTER,
                Icon::X.codepoint().to_string(),
                icon_font,
                apply_dim(Color32::WHITE, dimmed, opacity),
            );
        }
        ReviewMark::MissedCorrect => {
            painter.circle_stroke(center, radius, Stroke::new((2.0 * scale).max(1.0), color));
            painter.text(
                center,
                Align2::CENTER_CENTER,
                Icon::Check.codepoint().to_string(),
                icon_font,
                color,
            );
        }
    }
}

/// A drag item's badge at its top-right corner.
pub(super) fn paint_drag_mark(
    painter: &Painter,
    rect: Rect,
    scale: f32,
    mark: ReviewMark,
    dimmed: bool,
    opacity: f32,
) {
    let radius = (rect.height().min(rect.width()) * 0.3)
        .min(MAX_MARK_RADIUS * scale)
        .max(0.0);
    if radius <= 0.0 {
        return;
    }
    let inset = 8.0 * scale;
    let center = pos2(
        (rect.max.x - inset - radius).max(rect.min.x),
        (rect.min.y + inset + radius).min(rect.max.y),
    );
    let color = apply_dim(review_mark_color(painter.ctx(), mark), dimmed, opacity);
    let icon_font = FontId::new((radius * 1.2).max(1.0), FontFamily::Name("phosphor".into()));
    match mark {
        ReviewMark::Correct => {
            painter.circle_filled(center, radius, color);
            painter.text(
                center,
                Align2::CENTER_CENTER,
                Icon::Check.codepoint().to_string(),
                icon_font,
                apply_dim(Color32::WHITE, dimmed, opacity),
            );
        }
        ReviewMark::Incorrect => {
            painter.circle_filled(center, radius, color);
            painter.text(
                center,
                Align2::CENTER_CENTER,
                Icon::X.codepoint().to_string(),
                icon_font,
                apply_dim(Color32::WHITE, dimmed, opacity),
            );
        }
        ReviewMark::MissedCorrect => {
            painter.circle_stroke(center, radius, Stroke::new((2.0 * scale).max(1.0), color));
            painter.text(
                center,
                Align2::CENTER_CENTER,
                Icon::Check.codepoint().to_string(),
                icon_font,
                color,
            );
        }
    }
}

/// A row's outline in its mark colour.
pub(super) fn paint_review_outline(
    painter: &Painter,
    rect: Rect,
    scale: f32,
    mark: Option<ReviewMark>,
    dimmed: bool,
    opacity: f32,
) {
    let Some(mark) = mark else {
        return;
    };
    let color = apply_dim(review_mark_color(painter.ctx(), mark), dimmed, opacity);
    painter.rect_stroke(
        rect,
        CornerRadius::same((6.0 * scale).clamp(0.0, 255.0).round() as u8),
        Stroke::new((2.0 * scale).max(1.0), color),
        StrokeKind::Inside,
    );
}

/// The ring around an object picked on the slide: the accent colour between two white
/// lines, so it shows on any background.
pub(super) fn paint_pick_ring(painter: &Painter, rect: Rect, scale: f32, color: Color32) {
    let line = (3.0 * scale).max(1.5);
    let radius = CornerRadius::same((6.0 * scale).clamp(0.0, 255.0).round() as u8);
    let white = Color32::from_white_alpha(color.a());
    let ring = rect.expand(line);
    painter.rect_stroke(
        ring,
        radius,
        Stroke::new(line * 2.0, white),
        StrokeKind::Middle,
    );
    painter.rect_stroke(ring, radius, Stroke::new(line, color), StrokeKind::Middle);
}

/// How far a slider's track is inset so its thumb stays inside the frame.
fn slider_inset(rect: Rect) -> f32 {
    rect.width().min(rect.height()).max(0.0) * 0.5
}

/// Cap the requested radius at the track inset, including at either stop.
pub(crate) fn slider_thumb_radius(rect: Rect, handle_size: f32, scale: f32) -> f32 {
    slider_handle_radius(handle_size, scale).min(slider_inset(rect))
}

/// The track line of a slider, inset from the frame for the thumb.
#[must_use]
pub fn slider_track_rect(rect: Rect, orientation: coursecraft_course::Orientation) -> Rect {
    let inset = slider_inset(rect);
    match orientation {
        coursecraft_course::Orientation::Horizontal => Rect::from_min_max(
            pos2(rect.left() + inset, rect.center().y),
            pos2(rect.right() - inset, rect.center().y),
        ),
        coursecraft_course::Orientation::Vertical => Rect::from_min_max(
            pos2(rect.center().x, rect.top() + inset),
            pos2(rect.center().x, rect.bottom() - inset),
        ),
    }
}

/// The filled part of a slider's track for a `0..=1` fraction.
#[must_use]
pub fn slider_fill_rect(
    rect: Rect,
    orientation: coursecraft_course::Orientation,
    fraction: f32,
) -> Rect {
    let track = slider_track_rect(rect, orientation);
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    match orientation {
        coursecraft_course::Orientation::Horizontal => Rect::from_min_max(
            track.min,
            pos2(track.left() + track.width() * fraction, track.bottom()),
        ),
        coursecraft_course::Orientation::Vertical => Rect::from_min_max(
            pos2(track.left(), track.bottom() - track.height() * fraction),
            track.max,
        ),
    }
}

/// Centre of a slider's thumb for a `0..=1` fraction. Vertical sliders put
/// min at the bottom.
#[must_use]
pub fn slider_thumb_center(
    rect: Rect,
    orientation: coursecraft_course::Orientation,
    fraction: f32,
) -> egui::Pos2 {
    let track = slider_track_rect(rect, orientation);
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    match orientation {
        coursecraft_course::Orientation::Horizontal => {
            pos2(track.left() + track.width() * fraction, track.center().y)
        }
        coursecraft_course::Orientation::Vertical => {
            pos2(track.center().x, track.bottom() - track.height() * fraction)
        }
    }
}

/// Requested radius of a slider thumb before fitting it to its frame, in screen pixels for `handle_size` (slide-pixel diameter).
#[must_use]
pub fn slider_handle_radius(handle_size: f32, scale: f32) -> f32 {
    let diameter = coursecraft_course::clamp_slider_handle_size(handle_size);
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    (diameter * 0.5 * scale).max(2.0)
}

/// Distance from the centre for an angle in degrees clockwise from 12 o'clock.
#[must_use]
pub fn dial_point(center: egui::Pos2, radius: f32, degrees: f32) -> egui::Pos2 {
    let radians = degrees.to_radians();
    pos2(
        center.x + radius * radians.sin(),
        center.y - radius * radians.cos(),
    )
}

/// The filled part of a progress bar for a `0..=1` fraction, left to right.
#[must_use]
pub fn progress_bar_fill_rect(rect: Rect, fraction: f32) -> Rect {
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    Rect::from_min_max(
        rect.min,
        pos2(rect.left() + rect.width() * fraction, rect.bottom()),
    )
}

/// Point on a progress ring at `fraction` of a full clockwise turn from 12.
#[must_use]
pub fn progress_ring_point(center: egui::Pos2, radius: f32, fraction: f32) -> egui::Pos2 {
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    dial_point(center, radius, fraction * 360.0)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_timer(
    painter: &Painter,
    screen_rect: Rect,
    scale: f32,
    runs: &[ResolvedTextRun],
    align: &Align,
    valign: &VAlign,
    format: TimerFormat,
    authoring: bool,
    dimmed: bool,
    opacity: f32,
    theme_text_color: Color32,
) {
    if format == TimerFormat::Hidden {
        if !authoring {
            return;
        }
        // The canvas shows a small labelled placeholder for a hidden timer.
        let border = apply_dim(
            crate::design::palette(painter.ctx()).border_strong,
            dimmed,
            opacity,
        );
        let radius = (6.0 * scale).clamp(0.0, 255.0).round() as u8;
        painter.rect_stroke(
            screen_rect,
            CornerRadius::same(radius),
            Stroke::new((1.0 * scale).max(1.0), border),
            StrokeKind::Inside,
        );
        let color = apply_dim(theme_text_color, dimmed, opacity);
        let font_size = (14.0 * scale).max(1.0);
        let font = crate::font::slide_font(painter.ctx(), false, false, font_size);
        let label = "Timer (hidden)";
        let galley = crate::text_layout::layout_with_text_language(
            painter,
            label.to_owned(),
            font,
            color,
            screen_rect.width(),
        );
        let pos = pos2(
            screen_rect.center().x - galley.size().x * 0.5,
            screen_rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(pos, galley, color);
        return;
    }
    paint_text(
        painter,
        screen_rect,
        scale,
        runs,
        &[],
        align,
        valign,
        coursecraft_course::Autofit::None,
        dimmed,
        opacity,
        theme_text_color,
    );
}

/// The empty part of a meter. A meter belongs to the slide, so it doesn't follow the editor
/// theme.
const METER_TRACK: Color32 = Color32::from_rgb(0xC9, 0xCD, 0xD4);

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_progress_meter(
    painter: &Painter,
    rect: Rect,
    scale: f32,
    fraction: f32,
    style: MeterStyle,
    show_value: bool,
    percent: u8,
    dimmed: bool,
    opacity: f32,
    accent: Color32,
    text_color: Color32,
) {
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (full_ink, track_ink) = (
        readable(text_color, accent, 4.5),
        readable(text_color, METER_TRACK, 4.5),
    );
    // Where the value stands on the bar, and where the filled part of it ends.
    let mut value_on_bar = None;
    let font_size = (16.0 * scale).max(1.0);
    let accent = apply_dim(accent, dimmed, opacity);
    let track = apply_dim(METER_TRACK, dimmed, opacity);
    match style {
        MeterStyle::Bar => {
            let thickness =
                (rect.height() * 0.4).clamp(4.0 * scale, rect.height().max(4.0 * scale));
            let band = Rect::from_center_size(rect.center(), vec2(rect.width(), thickness));
            let radius = (thickness * 0.5).clamp(0.0, 255.0).round() as u8;
            painter.rect_filled(band, CornerRadius::same(radius), track);
            let fill = progress_bar_fill_rect(band, fraction);
            if fill.width() > 0.0 {
                let fill_band =
                    Rect::from_center_size(fill.center(), vec2(fill.width(), thickness));
                painter.rect_filled(fill_band, CornerRadius::same(radius), accent);
            }
            // On a bar thinner than the figures they stand on the slide instead.
            if thickness >= font_size * 0.7 {
                value_on_bar = Some(fill.right());
            }
        }
        MeterStyle::Ring => {
            let side = rect.width().min(rect.height());
            if !side.is_finite() || side <= 0.0 {
                return;
            }
            let thickness = coursecraft_course::safe_clamp(side * 0.18, 2.0 * scale, side * 0.5);
            let center = rect.center();
            let radius = (side * 0.5 - thickness * 0.5).max(1.0);
            // Drawn the way the filled part is, so that the two lie on each other.
            let round: Vec<_> = (0..64)
                .map(|i| progress_ring_point(center, radius, i as f32 / 64.0))
                .collect();
            painter.add(egui::Shape::closed_line(
                round,
                Stroke::new(thickness, track),
            ));
            if fraction > 0.0 {
                let steps = (64.0 * fraction).ceil().max(1.0) as usize;
                let points: Vec<_> = (0..=steps)
                    .map(|i| {
                        let t = fraction * i as f32 / steps as f32;
                        progress_ring_point(center, radius, t)
                    })
                    .collect();
                // One continuous stroke: separate segments show as bands where they meet.
                painter.add(egui::Shape::line(points, Stroke::new(thickness, accent)));
            }
        }
    }
    if show_value {
        let font = crate::font::slide_font(painter.ctx(), false, false, font_size);
        // One figure at a time: each takes a colour that reads on what is under it. A clip
        // would not follow a turned meter.
        let figures: Vec<_> = format!("{percent}%")
            .chars()
            .map(|c| {
                crate::text_layout::layout_with_text_language(
                    painter,
                    c.to_string(),
                    font.clone(),
                    Color32::PLACEHOLDER,
                    f32::INFINITY,
                )
            })
            .collect();
        let width: f32 = figures.iter().map(|figure| figure.size().x).sum();
        let mut x = rect.center().x - width * 0.5;
        for figure in figures {
            let size = figure.size();
            let ink = match value_on_bar {
                Some(end) if x + size.x * 0.5 <= end => full_ink,
                Some(_) => track_ink,
                None => text_color,
            };
            let pos = pos2(x, rect.center().y - size.y * 0.5);
            painter.galley(pos, figure, apply_dim(ink, dimmed, opacity));
            x += size.x;
        }
    }
}

/// Value fraction of a dial or slider, clamped to `0..=1`.
#[must_use]
pub fn value_fraction(value: f64, min: f64, max: f64) -> f32 {
    if !value.is_finite() || !min.is_finite() || !max.is_finite() || max <= min {
        return 0.0;
    }
    let fraction = (value - min) / (max - min);
    if fraction.is_finite() {
        fraction.clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_input_visual(
    painter: &Painter,
    visual: &Visual,
    rect: Rect,
    scale: f32,
    dimmed: bool,
    opacity: f32,
    theme: Option<&coursecraft_course::Theme>,
    colors: (Color32, Color32),
) {
    let (text_color, accent) = colors;
    let accent = apply_dim(accent, dimmed, opacity);
    let text_color = apply_dim(text_color, dimmed, opacity);
    let muted = apply_dim(Color32::from_rgb(0x8A, 0x8A, 0x8A), dimmed, opacity);
    let border = apply_dim(Color32::from_rgb(0xD0, 0xD4, 0xDC), dimmed, opacity);
    let track = apply_dim(Color32::from_rgb(0xC9, 0xCD, 0xD4), dimmed, opacity);
    let stroke_w = (1.0 * scale).max(1.0);
    match visual {
        Visual::TextEntry {
            text,
            placeholder,
            multiline,
        } => {
            let radius = (6.0 * scale).clamp(0.0, 255.0).round() as u8;
            painter.rect_filled(
                rect,
                CornerRadius::same(radius),
                apply_dim(Color32::WHITE, dimmed, opacity),
            );
            painter.rect_stroke(
                rect,
                CornerRadius::same(radius),
                Stroke::new(stroke_w, border),
                StrokeKind::Inside,
            );
            let pad = 8.0 * scale;
            let inner = Rect::from_min_max(
                pos2(rect.left() + pad, rect.top() + pad * 0.5),
                pos2(rect.right() - pad, rect.bottom() - pad * 0.5),
            );
            if inner.width() <= 0.0 || inner.height() <= 0.0 {
                return;
            }
            let shown = if text.is_empty() { placeholder } else { text };
            let color = if text.is_empty() {
                muted
            } else {
                apply_dim(box_ink(colors.0), dimmed, opacity)
            };
            let font_size = (22.0 * scale).max(1.0);
            let font = crate::font::question_body_font(painter.ctx(), theme, font_size);
            let wrap = if *multiline {
                inner.width()
            } else {
                f32::INFINITY
            };
            let galley = crate::text_layout::layout_with_text_language(
                painter,
                shown.clone(),
                font,
                color,
                wrap,
            );
            let clip = painter.with_clip_rect(rect.intersect(inner));
            let origin = if *multiline {
                inner.min
            } else {
                pos2(inner.left(), rect.center().y - galley.size().y * 0.5)
            };
            clip.galley(origin, galley, color);
        }
        Visual::Slider {
            value,
            min,
            max,
            orientation,
            handle_size,
            ..
        } => {
            let fraction = value_fraction(*value, *min, *max);
            let track_rect = slider_track_rect(rect, *orientation);
            if track_rect.width() >= 0.0 && track_rect.height() >= 0.0 {
                let thickness = (6.0 * scale).max(2.0);
                let band = match orientation {
                    coursecraft_course::Orientation::Horizontal => Rect::from_center_size(
                        track_rect.center(),
                        vec2(track_rect.width(), thickness),
                    ),
                    coursecraft_course::Orientation::Vertical => Rect::from_center_size(
                        track_rect.center(),
                        vec2(thickness, track_rect.height()),
                    ),
                };
                let radius = (thickness * 0.5).clamp(0.0, 255.0).round() as u8;
                painter.rect_filled(band, CornerRadius::same(radius), track);
            }
            let fill = slider_fill_rect(rect, *orientation, fraction);
            let thickness = (6.0 * scale).max(2.0);
            let fill_band = match orientation {
                coursecraft_course::Orientation::Horizontal => {
                    Rect::from_center_size(fill.center(), vec2(fill.width(), thickness))
                }
                coursecraft_course::Orientation::Vertical => {
                    Rect::from_center_size(fill.center(), vec2(thickness, fill.height()))
                }
            };
            let radius = (thickness * 0.5).clamp(0.0, 255.0).round() as u8;
            painter.rect_filled(fill_band, CornerRadius::same(radius), accent);
            let radius = slider_thumb_radius(rect, *handle_size, scale);
            painter.circle_filled(
                slider_thumb_center(rect, *orientation, fraction),
                radius,
                accent,
            );
        }
        Visual::Dial {
            value,
            min,
            max,
            start_angle,
            end_angle,
            ..
        } => {
            let fraction = value_fraction(*value, *min, *max);
            let center = rect.center();
            let radius = (rect.width().min(rect.height()) * 0.5 - 10.0 * scale).max(1.0);
            let start = f64::from(*start_angle);
            let span = (f64::from(*end_angle) - start).max(0.0);
            let full = super::ellipse_segment_count(radius * painter.pixels_per_point());
            let arc_steps = |sweep: f64| {
                ((full as f64 * sweep / 360.0).ceil() as usize)
                    .clamp(1, crate::shape_geometry::MAX_CIRCLE_SEGMENTS)
            };
            let steps = arc_steps(span);
            let mut track_points = Vec::with_capacity(steps + 1);

            for i in 0..=steps {
                let t = i as f64 / steps as f64;
                let angle = start + span * t;
                #[allow(clippy::cast_possible_truncation)]
                let point = dial_point(center, radius, angle as f32);
                track_points.push(point);
            }
            painter.add(PathShape::line(
                track_points,
                Stroke::new((6.0 * scale).max(2.0), track),
            ));
            if fraction > 0.0 {
                let fill_span = span * f64::from(fraction);
                let steps = arc_steps(fill_span);
                let fill_points = (0..=steps)
                    .map(|i| {
                        dial_point(
                            center,
                            radius,
                            (start + fill_span * i as f64 / steps as f64) as f32,
                        )
                    })
                    .collect();
                painter.add(PathShape::line(
                    fill_points,
                    Stroke::new((6.0 * scale).max(2.0), accent),
                ));
            }
            #[allow(clippy::cast_possible_truncation)]
            let pointer_angle = (start + span * f64::from(fraction)) as f32;
            let tip = dial_point(center, radius * 0.72, pointer_angle);
            painter.add(PathShape::line(
                vec![center, tip],
                Stroke::new((3.0 * scale).max(1.0), accent),
            ));
            painter.circle_filled(center, (4.0 * scale).max(1.0), accent);
        }
        Visual::Checkbox { checked, label } => {
            let size = (20.0 * scale).min(rect.height()).max(2.0);
            let marker = Rect::from_min_size(
                pos2(rect.left() + 6.0 * scale, rect.center().y - size * 0.5),
                vec2(size, size),
            );
            let radius = (3.0 * scale).clamp(0.0, 255.0).round() as u8;
            if *checked {
                painter.rect_filled(marker, CornerRadius::same(radius), accent);
                let check = vec![
                    pos2(marker.left() + size * 0.22, marker.center().y),
                    pos2(
                        marker.center().x - size * 0.05,
                        marker.bottom() - size * 0.28,
                    ),
                    pos2(marker.right() - size * 0.20, marker.top() + size * 0.26),
                ];
                painter.add(PathShape::line(
                    check,
                    Stroke::new((2.5 * scale).max(1.0), Color32::WHITE),
                ));
            } else {
                painter.rect_filled(
                    marker,
                    CornerRadius::same(radius),
                    apply_dim(Color32::WHITE, dimmed, opacity),
                );
                painter.rect_stroke(
                    marker,
                    CornerRadius::same(radius),
                    Stroke::new((2.0 * scale).max(1.0), border),
                    StrokeKind::Inside,
                );
            }
            if !label.is_empty() {
                let font_size = (22.0 * scale).max(1.0);
                let font = crate::font::question_body_font(painter.ctx(), theme, font_size);
                let x = marker.right() + 8.0 * scale;
                let width = (rect.right() - x).max(0.0);
                let galley = crate::text_layout::layout_with_text_language(
                    painter,
                    label.clone(),
                    font,
                    text_color,
                    width,
                );
                painter.galley(
                    pos2(x, rect.center().y - galley.size().y * 0.5),
                    galley,
                    text_color,
                );
            }
        }
        Visual::RadioGroup { options } => {
            let size = (20.0 * scale).max(2.0);
            let row_h = rect.height() / (options.len().max(1) as f32);
            for (i, (label, _value, selected)) in options.iter().enumerate() {
                #[allow(clippy::cast_precision_loss)]
                let center_y = rect.top() + row_h * (i as f32 + 0.5);
                let center = pos2(rect.left() + 6.0 * scale + size * 0.5, center_y);
                let ring = Stroke::new((2.0 * scale).max(1.0), border);
                if *selected {
                    painter.circle_filled(center, size * 0.5, accent);
                    painter.circle_filled(center, size * 0.22, Color32::WHITE);
                } else {
                    painter.circle_filled(
                        center,
                        size * 0.5,
                        apply_dim(Color32::WHITE, dimmed, opacity),
                    );
                    painter.circle_stroke(center, size * 0.5, ring);
                }
                if !label.is_empty() {
                    let font_size = (22.0 * scale).max(1.0);
                    let font = crate::font::question_body_font(painter.ctx(), theme, font_size);
                    let x = center.x + size;
                    let width = (rect.right() - x).max(0.0);
                    let galley = crate::text_layout::layout_with_text_language(
                        painter,
                        label.clone(),
                        font,
                        text_color,
                        width,
                    );
                    painter.galley(
                        pos2(x, center_y - galley.size().y * 0.5),
                        galley,
                        text_color,
                    );
                }
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_marker_dot(
    painter: &Painter,
    screen_rect: Rect,
    scale: f32,
    icon: MarkerIcon,
    color: Color32,
    pulse: bool,
    dimmed: bool,
    opacity: f32,
) {
    if !screen_rect.is_positive() {
        return;
    }
    let dot_color = apply_dim(color, dimmed, opacity);
    let radius = screen_rect.width().min(screen_rect.height()) * 0.5;
    let center = screen_rect.center();
    if pulse && crate::design::paint_quality(painter.ctx()).marker_pulse {
        let phase = (painter.ctx().input(|i| i.time) as f32 * 1.2).fract();
        let ring = radius + phase * (radius * 0.9);
        let alpha = ((1.0 - phase) * 0.35).clamp(0.0, 1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let alpha = (alpha * 255.0) as u8;
        let ring_color =
            Color32::from_rgba_unmultiplied(dot_color.r(), dot_color.g(), dot_color.b(), alpha);
        painter.circle_stroke(
            center,
            ring,
            Stroke::new((1.5 * scale).max(1.0), ring_color),
        );
        painter
            .ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }
    painter.circle_filled(center, radius, dot_color);
    paint_marker_icon(painter, center, radius, icon, scale);
}

const MARKER_CARD_PAD: f32 = 10.0;

/// Marker card geometry measured in slide pixels.
pub struct MarkerCardLayout {
    pub card_rect: Rect,
    text_width: f32,
    title_height: f32,
    body_height: f32,
    separator: f32,
}

fn sanitize_marker_dot_scale(dot_scale: f32) -> f32 {
    if dot_scale.is_finite() {
        dot_scale.clamp(0.5, 8.0)
    } else {
        1.0
    }
}

fn marker_title_run(title: &str, dot_scale: f32, color: Color32) -> ResolvedTextRun {
    let dot_scale = sanitize_marker_dot_scale(dot_scale);
    ResolvedTextRun {
        weight: None,
        text: title.to_owned(),
        size: (16.0 * dot_scale).clamp(1.0, coursecraft_course::MAX_TEXT_SIZE),
        color,
        bold: true,
        italic: false,
        underline: false,
        font: None,
        link: None,
        strikethrough: false,
        baseline: coursecraft_course::Baseline::Normal,
        letter_spacing: 0.0,
        highlight: None,
        shadow: false,
        caps: coursecraft_course::TextCaps::None,
        underline_style: None,
        underline_color: None,
    }
}

/// Measure and place an open marker card in slide coordinates.
#[must_use]
pub fn layout_marker_card(
    ctx: &egui::Context,
    item: &crate::compose::DrawItem,
    slide_size: egui::Vec2,
    offset: egui::Vec2,
) -> Option<MarkerCardLayout> {
    let Visual::Marker {
        title,
        body,
        paragraphs,
        open: true,
        dot_scale,
        label_width,
        label_side,
        ..
    } = &item.visual
    else {
        return None;
    };
    if !slide_size.x.is_finite()
        || !slide_size.y.is_finite()
        || slide_size.x <= 0.0
        || slide_size.y <= 0.0
        || !offset.x.is_finite()
        || !offset.y.is_finite()
    {
        return None;
    }
    let dot = marker_dot_bounds(item)?;
    let dot_scale = sanitize_marker_dot_scale(*dot_scale);
    let slide = Rect::from_min_size(egui::Pos2::ZERO, slide_size);
    let pad = MARKER_CARD_PAD;
    let fixed_width = label_width.filter(|w| w.is_finite()).map(|w| {
        w.clamp(
            coursecraft_course::MIN_MARKER_LABEL_WIDTH,
            coursecraft_course::MAX_MARKER_LABEL_WIDTH,
        )
        .min(slide_size.x)
    });
    let max_width = fixed_width.unwrap_or_else(|| (360.0 * dot_scale).min(slide_size.x));
    let text_width = (max_width - pad * 2.0).max(1.0);
    let title_run = marker_title_run(title, dot_scale, Color32::WHITE);
    let measure = Rect::from_min_size(pos2(0.0, 0.0), vec2(text_width, 100_000.0));
    let title_laid = crate::text_layout::layout_text(
        ctx,
        measure,
        1.0,
        std::slice::from_ref(&title_run),
        &[],
        Align::Left,
        VAlign::Top,
        coursecraft_course::Autofit::None,
    );
    let body_laid = crate::text_layout::layout_text(
        ctx,
        measure,
        1.0,
        body,
        paragraphs,
        Align::Left,
        VAlign::Top,
        coursecraft_course::Autofit::None,
    );
    let title_height = if title.trim().is_empty() {
        0.0
    } else {
        title_laid.height
    };
    let body_height = if body.iter().all(|run| run.text.trim().is_empty()) {
        0.0
    } else {
        body_laid.height
    };
    let width = fixed_width.unwrap_or_else(|| {
        (title_laid.width.max(body_laid.width).min(text_width) + pad * 2.0).min(max_width)
    });
    let separator = if title_height > 0.0 && body_height > 0.0 {
        4.0
    } else {
        0.0
    };
    let height = (title_height + separator + body_height + pad * 2.0).min(slide_size.y);
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return None;
    }
    let card_rect =
        place_marker_card(dot, vec2(width, height), slide, *label_side).translate(offset);
    if !card_rect.is_finite() || !card_rect.is_positive() {
        return None;
    }
    Some(MarkerCardLayout {
        card_rect,
        text_width,
        title_height,
        body_height,
        separator,
    })
}

/// Bounds of the painted dot, including the item's and group's transforms.
pub(crate) fn marker_dot_bounds(item: &crate::compose::DrawItem) -> Option<Rect> {
    use crate::compose::{flip_point, rotate_point};

    let (sx, sy) = item.anim.scale;
    if item.opacity <= 0.0
        || !item.rect.is_positive()
        || !sx.is_finite()
        || !sy.is_finite()
        || sx < 1e-4
        || sy < 1e-4
    {
        return None;
    }
    let centre = item.rect.center();
    let radius = (item.rect.width() / sx).min(item.rect.height() / sy) * 0.5;
    let axis = |v| {
        flip_point(
            rotate_point(v, egui::Pos2::ZERO, item.rotation),
            egui::Pos2::ZERO,
            item.flip_h,
            item.flip_v,
        )
        .to_vec2()
    };
    let u = axis(pos2(radius * sx, 0.0));
    let v = axis(pos2(0.0, radius * sy));
    // The extrema of an affine-transformed circle come from its two basis vectors.
    let bounds = |centre, u: egui::Vec2, v: egui::Vec2| {
        Rect::from_center_size(centre, 2.0 * vec2(u.x.hypot(v.x), u.y.hypot(v.y)))
    };
    if item
        .clip_rect
        .is_some_and(|clip| !clip.intersect(bounds(centre, u, v)).is_positive())
    {
        return None;
    }
    let result = if let Some(group) = &item.group_anim {
        let (gx, gy) = group.sample.scale;
        let finite = |value: f32, default| if value.is_finite() { value } else { default };
        let scale = vec2(finite(gx, 1.0), finite(gy, 1.0));
        if group.sample.opacity <= 0.0 || scale.x < 1e-4 || scale.y < 1e-4 {
            return None;
        }
        let turn = |v: egui::Vec2| {
            rotate_point(
                (v * scale).to_pos2(),
                egui::Pos2::ZERO,
                group.sample.rotation_deg,
            )
            .to_vec2()
        };
        let pivot = group.frame.center();
        let offset = vec2(
            finite(group.sample.offset.0, 0.0),
            finite(group.sample.offset.1, 0.0),
        );
        bounds(pivot + turn(centre - pivot) + offset, turn(u), turn(v))
    } else {
        bounds(centre, u, v)
    };
    (result.is_finite() && result.is_positive()).then_some(result)
}

fn place_marker_card(
    dot: Rect,
    size: egui::Vec2,
    slide: Rect,
    preferred: Option<coursecraft_course::MarkerLabelSide>,
) -> Rect {
    use coursecraft_course::MarkerLabelSide::*;

    const GAP: f32 = 8.0;
    // Clockwise, starting at the top.
    const RING: [coursecraft_course::MarkerLabelSide; 8] = [
        Top,
        TopRight,
        Right,
        BottomRight,
        Bottom,
        BottomLeft,
        Left,
        TopLeft,
    ];

    let limit = pos2(
        (slide.max.x - size.x).max(slide.left()),
        (slide.max.y - size.y).max(slide.top()),
    );
    let clamp_x = |x: f32| x.clamp(slide.left(), limit.x);
    let clamp_y = |y: f32| y.clamp(slide.top(), limit.y);
    let right = dot.right() + GAP;
    let left = dot.left() - GAP - size.x;
    let top = dot.top() - GAP - size.y;
    let bottom = dot.bottom() + GAP;
    let middle_x = clamp_x(dot.center().x - size.x * 0.5);
    let aligned_y = clamp_y(dot.top());
    let candidate = |side| {
        let min = match side {
            Right => pos2(right, aligned_y),
            Left => pos2(left, aligned_y),
            Top => pos2(middle_x, top),
            Bottom => pos2(middle_x, bottom),
            TopLeft => pos2(left, top),
            TopRight => pos2(right, top),
            BottomRight => pos2(right, bottom),
            BottomLeft => pos2(left, bottom),
        };
        Rect::from_min_size(min, size)
    };
    let fits = |rect: &Rect| slide.contains_rect(*rect) && !rect.intersect(dot).is_positive();

    let fallback = if let Some(side) = preferred {
        let start = RING.iter().position(|entry| *entry == side).unwrap_or(0);
        if let Some(rect) = [0, 4, 1, 7, 2, 6, 3, 5]
            .into_iter()
            .map(|offset| candidate(RING[(start + offset) % RING.len()]))
            .find(fits)
        {
            return rect;
        }
        candidate(side)
    } else {
        if let Some(rect) = [Right, Left, Bottom, Top]
            .into_iter()
            .map(candidate)
            .find(fits)
        {
            return rect;
        }
        candidate(Top)
    };
    Rect::from_min_size(pos2(clamp_x(fallback.min.x), clamp_y(fallback.min.y)), size)
        .intersect(slide)
}

/// Fill the marker card frames used by hit-testing and the accessibility tree.
pub fn fill_marker_card_rects(
    ctx: &egui::Context,
    items: &mut [crate::compose::DrawItem],
    slide_size: coursecraft_course::Size,
) {
    let size = vec2(slide_size.w as f32, slide_size.h as f32);
    for item in items {
        crate::text_scroll::measure(ctx, item);
        let layout = layout_marker_card(ctx, item, size, egui::Vec2::ZERO);
        if let Visual::Marker { card_rect, .. } = &mut item.visual {
            *card_rect = layout.map(|layout| {
                let rect = layout.card_rect;
                coursecraft_course::Rect {
                    x: rect.min.x,
                    y: rect.min.y,
                    w: rect.width(),
                    h: rect.height(),
                }
            });
        }
    }
}

pub(super) fn paint_marker_card(
    painter: &Painter,
    t: &crate::layout::SlideTransform,
    item: &crate::compose::DrawItem,
    theme_text_color: Color32,
    offset: (f32, f32),
) {
    let Visual::Marker {
        title,
        body,
        paragraphs,
        dot_scale,
        open: true,
        ..
    } = &item.visual
    else {
        return;
    };
    let Some(layout) = layout_marker_card(
        painter.ctx(),
        item,
        t.slide_size(),
        vec2(offset.0, offset.1),
    ) else {
        return;
    };
    let card = t.to_screen_rect(layout.card_rect);
    if !card.intersects(painter.clip_rect()) {
        return;
    }
    let scale = t.scale();
    let pad = MARKER_CARD_PAD * scale;
    let text_width = layout.text_width * scale;
    let title_height = layout.title_height * scale;
    let body_height = layout.body_height * scale;
    let separator = layout.separator * scale;
    let dimmed = item.dimmed;
    let opacity = item.opacity
        * item.group_anim.as_ref().map_or(1.0, |group| {
            if group.sample.opacity.is_finite() {
                group.sample.opacity.clamp(0.0, 1.0)
            } else {
                1.0
            }
        });
    let title_color = apply_dim(theme_text_color, dimmed, opacity);
    let title_run = marker_title_run(title, *dot_scale, title_color);
    let body: Vec<_> = body
        .iter()
        .map(|run| ResolvedTextRun {
            color: apply_dim(run.color, dimmed, opacity),
            highlight: run.highlight.map(|c| apply_dim(c, dimmed, opacity)),
            underline_color: run.underline_color.map(|c| apply_dim(c, dimmed, opacity)),
            ..run.clone()
        })
        .collect();
    let body = body.as_slice();
    let (card_fill, card_border) = marker_card_colors(theme_text_color);
    let radius = (8.0 * scale).clamp(0.0, 255.0).round() as u8;
    painter.rect_filled(
        card,
        CornerRadius::same(radius),
        apply_dim(card_fill, dimmed, opacity),
    );
    painter.rect_stroke(
        card,
        CornerRadius::same(radius),
        Stroke::new(
            (1.0 * scale).max(1.0),
            apply_dim(card_border, dimmed, opacity),
        ),
        StrokeKind::Inside,
    );

    let painter = &painter.with_clip_rect(painter.clip_rect().intersect(card));
    let mut cursor = card.top() + pad;
    if title_height > 0.0 {
        let rect = Rect::from_min_size(
            pos2(card.left() + pad, cursor),
            vec2(text_width, title_height + 1.0),
        );
        let laid = crate::text_layout::layout_text(
            painter.ctx(),
            rect,
            scale,
            std::slice::from_ref(&title_run),
            &[],
            Align::Left,
            VAlign::Top,
            coursecraft_course::Autofit::None,
        );
        for paragraph in &laid.paragraphs {
            painter.galley(paragraph.pos, paragraph.galley.clone(), title_color);
        }
        cursor += title_height + separator;
    }
    if body_height > 0.0 {
        let rect = Rect::from_min_size(
            pos2(card.left() + pad, cursor),
            vec2(text_width, body_height + 1.0),
        );
        let laid = crate::text_layout::layout_text(
            painter.ctx(),
            rect,
            scale,
            body,
            paragraphs,
            Align::Left,
            VAlign::Top,
            coursecraft_course::Autofit::None,
        );
        let fallback = apply_dim(theme_text_color, dimmed, opacity);
        for paragraph in &laid.paragraphs {
            crate::text_layout::paint_paragraph_backdrop(painter, paragraph);
            painter.galley(paragraph.pos, paragraph.galley.clone(), fallback);
            crate::text_layout::paint_underlines(painter, paragraph, paragraph.pos);
            if let Some(marker) = &paragraph.marker {
                painter.galley(marker.pos, marker.galley.clone(), fallback);
            }
        }
    }
}

fn paint_marker_icon(
    painter: &Painter,
    center: egui::Pos2,
    radius: f32,
    icon: MarkerIcon,
    scale: f32,
) {
    let color = Color32::WHITE;
    let unit = (radius * 0.42).max(1.0);
    let stroke = Stroke::new((2.0 * scale).max(1.0), color);
    match icon {
        MarkerIcon::Info => {
            painter.circle_filled(center + vec2(0.0, -unit * 0.8), unit * 0.16, color);
            painter.line_segment(
                [
                    center + vec2(0.0, -unit * 0.3),
                    center + vec2(0.0, unit * 0.8),
                ],
                stroke,
            );
        }
        MarkerIcon::Plus => {
            painter.line_segment(
                [
                    center + vec2(-unit * 0.8, 0.0),
                    center + vec2(unit * 0.8, 0.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    center + vec2(0.0, -unit * 0.8),
                    center + vec2(0.0, unit * 0.8),
                ],
                stroke,
            );
        }
        MarkerIcon::Question => {
            let font = crate::font::slide_font(painter.ctx(), true, false, unit * 1.8);
            painter.text(center, egui::Align2::CENTER_CENTER, "?", font, color);
        }
        MarkerIcon::Star => {
            let mut points = Vec::with_capacity(11);
            let outer = unit * 1.05;
            let inner = outer * 0.45;
            for index in 0..10 {
                let angle =
                    -std::f32::consts::FRAC_PI_2 + (index as f32) * std::f32::consts::PI / 5.0;
                let length = if index % 2 == 0 { outer } else { inner };
                points.push(center + vec2(angle.cos() * length, angle.sin() * length));
            }
            if let Some(first) = points.first().copied() {
                points.push(first);
            }
            painter.add(PathShape::line(points, stroke));
        }
        MarkerIcon::Pin => {
            painter.circle_filled(center + vec2(0.0, -unit * 0.35), unit * 0.55, color);
            painter.line_segment(
                [
                    center + vec2(0.0, unit * 0.2),
                    center + vec2(0.0, unit * 1.05),
                ],
                stroke,
            );
        }
    }
}

/// A marker card belongs to the slide, not the editor, so it contrasts with the
/// course's text colour whichever appearance the app is in.
pub(super) fn marker_card_colors(text: Color32) -> (Color32, Color32) {
    let luminance =
        0.2126 * f32::from(text.r()) + 0.7152 * f32::from(text.g()) + 0.0722 * f32::from(text.b());
    if luminance < 128.0 {
        (Color32::WHITE, Color32::from_rgb(0xD5, 0xD9, 0xE0))
    } else {
        (
            Color32::from_rgb(0x24, 0x26, 0x2B),
            Color32::from_rgb(0x4A, 0x4D, 0x55),
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_scroll_panel(
    painter: &Painter,
    screen_rect: Rect,
    scale: f32,
    content_height: f32,
    bar: ScrollBar,
    authoring: bool,
    thumb: Option<Rect>,
    dimmed: bool,
    opacity: f32,
    theme_text_color: Color32,
) {
    if !screen_rect.is_positive() {
        return;
    }
    let palette = crate::design::palette(painter.ctx());
    if authoring {
        let stroke = Stroke::new(
            (1.0 * scale).max(1.0),
            apply_dim(palette.border_strong, dimmed, opacity),
        );
        painter.rect_stroke(screen_rect, CornerRadius::ZERO, stroke, StrokeKind::Inside);
        if content_height.is_finite() && content_height > screen_rect.height() / scale.max(1e-6) {
            let bottom = screen_rect.top()
                + (content_height * scale).min(screen_rect.height().max(0.0) + 100_000.0);
            let content_rect = Rect::from_min_max(
                screen_rect.min,
                pos2(screen_rect.right(), bottom.max(screen_rect.top())),
            );
            painter.rect_stroke(
                content_rect,
                CornerRadius::ZERO,
                Stroke::new(
                    (1.0 * scale).max(1.0),
                    apply_dim(palette.text_tertiary, dimmed, opacity * 0.6),
                ),
                StrokeKind::Inside,
            );
        }
        return;
    }
    if bar == ScrollBar::Visible
        && let Some(thumb) = thumb
        && thumb.is_positive()
    {
        let radius = (thumb.width() * 0.5).clamp(0.0, 255.0).round() as u8;
        painter.rect_filled(
            thumb,
            CornerRadius::same(radius),
            apply_dim(
                Color32::from_rgba_unmultiplied(
                    theme_text_color.r(),
                    theme_text_color.g(),
                    theme_text_color.b(),
                    110,
                ),
                dimmed,
                opacity,
            ),
        );
    }
}

pub(super) fn paint_selection_bar(painter: &Painter, rect: Rect, scale: f32, color: Color32) {
    let inner = rect.shrink(4.0 * scale);
    if inner.is_positive() {
        painter.rect_filled(
            Rect::from_min_size(
                inner.min,
                vec2((4.0 * scale).min(inner.width()), inner.height()),
            ),
            1.0,
            color,
        );
    }
}

pub(super) fn paint_question_box(
    painter: &Painter,
    rect: Rect,
    scale: f32,
    row: RowColors,
    outline: Option<Color32>,
) {
    let radius = CornerRadius::same((6.0 * scale).clamp(0.0, 255.0).round() as u8);
    painter.rect_filled(rect, radius, row.fill);
    let width = if outline.is_some() { 2.0 } else { row.width };
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new((width * scale).max(1.0), outline.unwrap_or(row.border)),
        StrokeKind::Inside,
    );
}

fn paint_inset_label(
    painter: &Painter,
    rect: Rect,
    scale: f32,
    inset: f32,
    text: &str,
    font_id: egui::FontId,
    color: Color32,
) {
    let x = rect.min.x + inset * scale;
    let width = (rect.max.x - x).max(0.0);
    let galley = crate::text_layout::layout_with_text_language(
        painter,
        text.to_owned(),
        font_id,
        color,
        width,
    );
    let y = rect.center().y - galley.size().y * 0.5;
    painter.galley(pos2(x, y), galley, color);
}

fn paint_triangle(painter: &Painter, rect: Rect, up: bool, color: Color32) {
    let center = rect.center();
    let w = rect.width() * 0.28;
    let h = rect.height() * 0.22;
    let points = if up {
        vec![
            pos2(center.x, center.y - h),
            pos2(center.x - w, center.y + h),
            pos2(center.x + w, center.y + h),
        ]
    } else {
        vec![
            pos2(center.x, center.y + h),
            pos2(center.x - w, center.y - h),
            pos2(center.x + w, center.y - h),
        ]
    };
    painter.add(PathShape::convex_polygon(points, color, Stroke::NONE));
}
