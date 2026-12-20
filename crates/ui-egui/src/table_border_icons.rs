//! Small icons painted with the egui painter for table borders and pens.
//!
//! The icon font has no border glyphs, so Table Tools › Borders draws its own: a
//! 2×2 grid in faint dashed lines with the edges a border set touches drawn strong.
//! The pen previews (weight and style) are painted here too, so the Table panel
//! can reuse them.

use coursecraft_course::DashStyle;
use egui::{Color32, Painter, Pos2, Rect, Stroke, pos2};

/// Upper bound on dash segments in one preview line, whatever the input.
const MAX_SEGMENTS: usize = 256;

/// Which edges of a 2×2 grid a border set draws: outer top, right, bottom, left,
/// then the inner horizontal and vertical lines. An unknown set draws none.
#[must_use]
pub fn border_edges(set: &str) -> [bool; 6] {
    match set {
        "all" => [true; 6],
        "outside" => [true, true, true, true, false, false],
        "inside" => [false, false, false, false, true, true],
        "top" => [true, false, false, false, false, false],
        "right" => [false, true, false, false, false, false],
        "bottom" => [false, false, true, false, false, false],
        "left" => [false, false, false, true, false, false],
        "inside_horizontal" => [false, false, false, false, true, false],
        "inside_vertical" => [false, false, false, false, false, true],
        _ => [false; 6],
    }
}

/// Paint the icon of border set `set` (`all`, `outside`, `inside`, `top`, `bottom`,
/// `left`, `right`, `inside_horizontal`, `inside_vertical`, or `none`) in `rect`:
/// every grid line in `faint`, dashed, and the set's edges solid in `strong`.
pub fn paint_border_icon(
    painter: &Painter,
    rect: Rect,
    set: &str,
    strong: Color32,
    faint: Color32,
) {
    let r = rect.shrink(1.5);
    if !r.is_finite() || r.width() <= 0.0 || r.height() <= 0.0 {
        return;
    }
    let (l, t, rr, b) = (r.min.x, r.min.y, r.max.x, r.max.y);
    let (mx, my) = (r.center().x, r.center().y);
    let lines: [[Pos2; 2]; 6] = [
        [pos2(l, t), pos2(rr, t)],
        [pos2(rr, t), pos2(rr, b)],
        [pos2(l, b), pos2(rr, b)],
        [pos2(l, t), pos2(l, b)],
        [pos2(l, my), pos2(rr, my)],
        [pos2(mx, t), pos2(mx, b)],
    ];
    let edges = border_edges(set);
    let faint_stroke = Stroke::new(1.0, faint);
    for (line, on) in lines.iter().zip(edges) {
        if !on {
            painter.extend(egui::Shape::dashed_line(line, faint_stroke, 1.5, 1.5));
        }
    }
    let strong_stroke = Stroke::new(1.5, strong);
    for (line, on) in lines.iter().zip(edges) {
        if on {
            painter.line_segment(*line, strong_stroke);
        }
    }
}

/// Paint a horizontal pen preview across `rect`: `width` thick (clamped to the
/// rect's height) in `dash` style.
pub fn paint_pen_line(painter: &Painter, rect: Rect, width: f32, dash: DashStyle, color: Color32) {
    if !rect.is_finite() || rect.width() <= 0.0 {
        return;
    }
    let width = if width.is_finite() { width } else { 1.0 };
    let width = width.clamp(0.5, rect.height().max(0.5));
    let y = rect.center().y;
    let stroke = Stroke::new(width, color);
    let pattern = dash.default_pattern();
    if pattern.is_empty() {
        painter.line_segment([pos2(rect.min.x, y), pos2(rect.max.x, y)], stroke);
        return;
    }
    // Patterns are multiples of the line width; keep thin dots visible.
    let unit = width.max(1.5);
    let mut x = rect.min.x;
    let mut i = 0usize;
    while x < rect.max.x && i < MAX_SEGMENTS {
        let len = pattern
            .get(i % pattern.len())
            .copied()
            .unwrap_or(1.0)
            .max(0.5)
            * unit;
        let end = (x + len).min(rect.max.x);
        if i.is_multiple_of(2) {
            painter.line_segment([pos2(x, y), pos2(end, y)], stroke);
        }
        x = end;
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn border_sets_draw_the_edges_they_name() {
        assert_eq!(border_edges("all"), [true; 6]);
        assert_eq!(border_edges("none"), [false; 6]);
        assert_eq!(border_edges("bogus"), [false; 6]);
        assert_eq!(border_edges("outside").iter().filter(|on| **on).count(), 4);
        assert_eq!(
            border_edges("inside"),
            [false, false, false, false, true, true]
        );
        assert!(border_edges("inside_vertical")[5]);
    }

    #[test]
    fn painting_hostile_rects_does_not_panic() {
        let ctx = egui::Context::default();
        let painter = Painter::new(
            ctx,
            egui::LayerId::background(),
            Rect::from_min_size(Pos2::ZERO, egui::vec2(100.0, 100.0)),
        );
        let bad = Rect::from_min_max(pos2(f32::NAN, 0.0), pos2(10.0, f32::INFINITY));
        paint_border_icon(&painter, bad, "all", Color32::WHITE, Color32::GRAY);
        paint_pen_line(&painter, bad, f32::NAN, DashStyle::Dot, Color32::WHITE);
        let tiny = Rect::from_min_size(Pos2::ZERO, egui::vec2(16.0, 16.0));
        paint_border_icon(&painter, tiny, "outside", Color32::WHITE, Color32::GRAY);
        paint_pen_line(&painter, tiny, 1e9, DashStyle::DashDot, Color32::WHITE);
    }
}
