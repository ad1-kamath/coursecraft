//! Schematic pictures of layouts for small tiles: a bar for the title, lines for text, a box
//! for content and a picture sign, in the layout's own colours and places.
//!
//! At the size of a menu tile the layout's prompts are a few pixels high and all layouts
//! look alike. The schematic replaces them only: the master's background and pictures are
//! drawn as they are, under it.

use coursecraft_course::{Align, Course, ObjectKind, PlaceholderKind, Slide, TextStyle, VAlign};
use coursecraft_render::{SlideTransform, contrast_ratio, parse_color};
use egui::{Color32, CornerRadius, Painter, Rect, Stroke, StrokeKind, pos2, vec2};

/// What one place of a layout is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sign {
    /// A thick bar.
    Title,
    /// Thin lines.
    Text,
    /// A box with lines in it: text, a picture or anything else goes here.
    Content,
    /// A box with a picture sign.
    Picture,
    /// A box with a play sign.
    Media,
}

/// One place of a layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Block {
    pub sign: Sign,
    /// In slide pixels.
    pub frame: Rect,
    /// Text size in slide pixels.
    size: f32,
    align: Align,
    valign: VAlign,
    ink: Color32,
    accent: Color32,
}

/// `color`, or black or white when it can hardly be seen on `paper`.
fn readable(color: Option<Color32>, paper: Color32) -> Color32 {
    match color {
        Some(color) if contrast_ratio(color, paper) >= 2.0 => color,
        _ if contrast_ratio(Color32::BLACK, paper) >= contrast_ratio(Color32::WHITE, paper) => {
            Color32::BLACK
        }
        _ => Color32::WHITE,
    }
}

/// The places of `layout` in `course`, in drawing order.
pub(crate) fn blocks(course: &Course, layout: &str) -> Vec<Block> {
    let Some(master) = course.master(layout) else {
        return Vec::new();
    };
    let probe = Slide {
        master: Some(layout.to_owned()),
        background: None,
        background_fill: None,
        ..master.clone()
    };
    let paper = parse_color(course.slide_background(&probe)).unwrap_or(Color32::WHITE);
    // Over a picture or a gradient the plain colour says nothing: the layout's colour stays.
    let plain = course.slide_background_fill(&probe).is_none();
    let accent = readable(parse_color(&course.theme.accent), paper);
    course
        .design_places(layout)
        .into_iter()
        .filter_map(|place| {
            let sign = match place.placeholder? {
                PlaceholderKind::Title => Sign::Title,
                PlaceholderKind::Text => Sign::Text,
                PlaceholderKind::Content => Sign::Content,
                PlaceholderKind::Picture => Sign::Picture,
                PlaceholderKind::Media => Sign::Media,
            };
            let style = match &place.kind {
                ObjectKind::Text { style, .. } => Some(style),
                _ => None,
            };
            let own = style.and_then(|s| parse_color(&s.color));
            let ink = match own {
                Some(own) if !plain => own,
                own => readable(own, paper),
            };
            let f = place.frame;
            Some(block(
                sign,
                Rect::from_min_size(pos2(f.x, f.y), vec2(f.w, f.h)),
                style,
                (ink, accent),
            ))
        })
        .collect()
}

fn block(
    sign: Sign,
    frame: Rect,
    style: Option<&TextStyle>,
    (ink, accent): (Color32, Color32),
) -> Block {
    Block {
        sign,
        frame,
        size: style.map_or(24.0, |s| s.size),
        align: style.map(|s| s.align).unwrap_or_default(),
        valign: style.map(|s| s.valign).unwrap_or_default(),
        ink,
        accent,
    }
}

/// The places of the basic layout `slug`, which no master holds.
pub(crate) fn basic_blocks(course: &Course, slug: &str) -> Vec<Block> {
    let paper = parse_color(&course.theme.background).unwrap_or(Color32::WHITE);
    let colors = (
        readable(parse_color(&course.theme.text), paper),
        readable(parse_color(&course.theme.accent), paper),
    );
    let (w, h) = (
        course.slide_size.w.max(1) as f32,
        course.slide_size.h.max(1) as f32,
    );
    // Left, top, right and bottom as parts of the slide.
    let places: &[(Sign, [f32; 4])] = match slug {
        "title" => &[(Sign::Title, [0.06, 0.42, 0.94, 0.58])],
        "title_content" => &[
            (Sign::Title, [0.06, 0.1, 0.94, 0.22]),
            (Sign::Content, [0.06, 0.28, 0.94, 0.9]),
        ],
        "two_columns" => &[
            (Sign::Title, [0.06, 0.1, 0.94, 0.22]),
            (Sign::Content, [0.06, 0.28, 0.48, 0.9]),
            (Sign::Content, [0.52, 0.28, 0.94, 0.9]),
        ],
        "picture_text" => &[
            (Sign::Title, [0.06, 0.1, 0.94, 0.22]),
            (Sign::Picture, [0.06, 0.28, 0.45, 0.9]),
            (Sign::Text, [0.49, 0.28, 0.94, 0.9]),
        ],
        _ => &[],
    };
    places
        .iter()
        .map(|&(sign, [left, top, right, bottom])| {
            let frame = Rect::from_min_max(pos2(left * w, top * h), pos2(right * w, bottom * h));
            Block {
                size: if sign == Sign::Title { 40.0 } else { 20.0 },
                ..block(sign, frame, None, colors)
            }
        })
        .collect()
}

/// Draw `blocks` with `t`, clipped by `painter`.
pub(crate) fn draw(painter: &Painter, t: &SlideTransform, blocks: &[Block]) {
    for block in blocks {
        let rect = t.to_screen_rect(block.frame);
        if !(rect.is_finite() && rect.width() > 2.0 && rect.height() > 1.0) {
            continue;
        }
        match block.sign {
            Sign::Title => {
                let high = ((t.scale() * block.size) * 0.6).clamp(5.0, 11.0);
                bars(painter, rect, block, high, &[0.62], block.ink);
            }
            Sign::Text => {
                let soft = block.ink.gamma_multiply(0.5);
                let widths: &[f32] = match (rect.height() / 6.0) as usize {
                    0 | 1 => &[0.5],
                    2 => &[0.7, 0.45],
                    _ => &[0.9, 0.8, 0.55],
                };
                bars(painter, rect, block, 2.5, widths, soft);
            }
            Sign::Content => {
                boxed(painter, rect, block);
                let inner = rect.shrink2(vec2(7.0, 6.0));
                let soft = block.ink.gamma_multiply(0.5);
                let widths = [0.85, 0.7, 0.8];
                for (row, width) in widths.into_iter().enumerate() {
                    let y = inner.min.y + 2.0 + row as f32 * 8.0;
                    if y + 2.0 > inner.max.y {
                        break;
                    }
                    painter.circle_filled(pos2(inner.min.x + 1.5, y), 1.5, block.accent);
                    let line = Rect::from_min_size(
                        pos2(inner.min.x + 6.0, y - 1.25),
                        vec2((inner.width() - 6.0).max(0.0) * width, 2.5),
                    );
                    painter.rect_filled(line, CornerRadius::same(1), soft);
                }
            }
            Sign::Picture => {
                boxed(painter, rect, block);
                crate::design_gallery::picture_mark(painter, rect, block.accent);
            }
            Sign::Media => {
                boxed(painter, rect, block);
                let r = (rect.width().min(rect.height()) * 0.22).clamp(3.0, 9.0);
                let c = rect.center();
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        pos2(c.x - r * 0.7, c.y - r),
                        pos2(c.x + r, c.y),
                        pos2(c.x - r * 0.7, c.y + r),
                    ],
                    block.accent,
                    Stroke::NONE,
                ));
            }
        }
    }
}

fn boxed(painter: &Painter, rect: Rect, block: &Block) {
    let corner = CornerRadius::same(2);
    painter.rect_filled(rect, corner, block.accent.gamma_multiply(0.1));
    painter.rect_stroke(
        rect,
        corner,
        Stroke::new(1.0, block.accent.gamma_multiply(0.55)),
        StrokeKind::Inside,
    );
}

/// Bars `high` pixels high, each a part of `rect`'s width, where the layout puts its text.
fn bars(painter: &Painter, rect: Rect, block: &Block, high: f32, widths: &[f32], color: Color32) {
    let pitch = high * 2.4;
    let all = pitch * widths.len().saturating_sub(1) as f32 + high;
    let spare = (rect.height() - all).max(0.0);
    let top = rect.min.y
        + match block.valign {
            VAlign::Top => spare.min(2.0),
            VAlign::Middle => spare * 0.5,
            VAlign::Bottom => spare,
        };
    for (row, part) in widths.iter().enumerate() {
        let width = rect.width() * part;
        let left = match block.align {
            Align::Center => rect.center().x - width * 0.5,
            Align::Right => rect.max.x - width,
            Align::Left | Align::Justify => rect.min.x,
        };
        let bar = Rect::from_min_size(pos2(left, top + row as f32 * pitch), vec2(width, high));
        painter.rect_filled(bar, CornerRadius::same(1), color);
    }
}
