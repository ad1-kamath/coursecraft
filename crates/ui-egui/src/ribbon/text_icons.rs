//! Icons drawn by hand for the text controls whose meaning no glyph of the icon font shows:
//! strikethrough, text shadow, character spacing, spelling and the like.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

use super::spec::{Action, TextOp, UiAction};

/// Paints an icon in a 16 px square, in the given colour.
pub type Paint = fn(&Painter, Rect, Color32);

/// The drawn icon of `action`, if it has one; other controls keep their glyph.
#[must_use]
pub fn of(action: Action) -> Option<Paint> {
    Some(match action {
        Action::Text(op) => match op {
            TextOp::Strikethrough => strikethrough,
            TextOp::Shadow => shadow,
            TextOp::Spacing => spacing,
            TextOp::Case => case,
            TextOp::Grow => grow,
            TextOp::Shrink => shrink,
            TextOp::ClearFormatting => clear,
            TextOp::Color => font_color,
            TextOp::Highlight => highlight,
            TextOp::IndentLess => indent_less,
            TextOp::IndentMore => indent_more,
            TextOp::LineSpacing => line_spacing,
            TextOp::Justify => justify,
            _ => return None,
        },
        Action::Ui(UiAction::Spelling) => spelling,
        _ => return None,
    })
}

fn letters(p: &Painter, at: Pos2, text: &str, size: f32, color: Color32) {
    p.text(
        at,
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(size),
        color,
    );
}

fn line(p: &Painter, from: Pos2, to: Pos2, color: Color32) {
    p.line_segment([from, to], Stroke::new(1.3, color));
}

/// A chevron at `c`; `dir` is the way it points.
fn arrow_head(p: &Painter, c: Pos2, dir: egui::Vec2, color: Color32) {
    let side = vec2(-dir.y, dir.x) * 2.4;
    p.add(Shape::line(
        vec![c - dir * 2.4 + side, c, c - dir * 2.4 - side],
        Stroke::new(1.3, color),
    ));
}

/// Text lines at these offsets from the top, from `left` to `right`.
fn rules(p: &Painter, r: Rect, ys: &[f32], left: f32, right: f32, color: Color32) {
    for y in ys {
        line(
            p,
            pos2(r.min.x + left, r.min.y + y),
            pos2(r.min.x + right, r.min.y + y),
            color,
        );
    }
}

fn strikethrough(p: &Painter, r: Rect, color: Color32) {
    letters(p, r.center(), "S", 15.0, color);
    line(
        p,
        pos2(r.min.x + 1.5, r.center().y + 0.5),
        pos2(r.max.x - 1.5, r.center().y + 0.5),
        color,
    );
}

fn shadow(p: &Painter, r: Rect, color: Color32) {
    // The shadow is drawn as strokes: it is a picture of a letter, not a second text.
    let soft = Stroke::new(1.8, color.gamma_multiply(0.4));
    let at = |x: f32, y: f32| pos2(r.min.x + x, r.min.y + y);
    p.add(Shape::line(
        vec![at(5.5, 15.0), at(10.0, 4.5), at(14.5, 15.0)],
        soft,
    ));
    p.line_segment([at(7.0, 11.8), at(13.0, 11.8)], soft);
    letters(p, r.center() - vec2(1.2, 1.0), "A", 15.0, color);
}

fn spacing(p: &Painter, r: Rect, color: Color32) {
    letters(p, r.center() - vec2(0.0, 3.0), "AV", 10.5, color);
    let y = r.max.y - 2.0;
    line(p, pos2(r.min.x + 1.0, y), pos2(r.max.x - 1.0, y), color);
    arrow_head(p, pos2(r.min.x + 0.5, y), vec2(-1.0, 0.0), color);
    arrow_head(p, pos2(r.max.x - 0.5, y), vec2(1.0, 0.0), color);
}

fn case(p: &Painter, r: Rect, color: Color32) {
    letters(p, r.center(), "Aa", 13.0, color);
}

fn grow(p: &Painter, r: Rect, color: Color32) {
    letters(p, r.center() - vec2(2.5, -0.5), "A", 15.0, color);
    arrow_head(
        p,
        pos2(r.max.x - 2.0, r.min.y + 3.0),
        vec2(0.0, -1.0),
        color,
    );
}

fn shrink(p: &Painter, r: Rect, color: Color32) {
    letters(p, r.center() - vec2(2.5, -1.5), "A", 11.5, color);
    arrow_head(p, pos2(r.max.x - 2.0, r.min.y + 5.0), vec2(0.0, 1.0), color);
}

fn clear(p: &Painter, r: Rect, color: Color32) {
    letters(p, r.center() - vec2(2.5, 1.0), "A", 14.0, color);
    let c = pos2(r.max.x - 3.0, r.max.y - 3.5);
    line(p, c - vec2(2.6, 2.6), c + vec2(2.6, 2.6), color);
    line(p, c + vec2(2.6, -2.6), c + vec2(-2.6, 2.6), color);
}

fn font_color(p: &Painter, r: Rect, color: Color32) {
    letters(p, r.center(), "A", 14.0, color);
}

/// A slanted marker pen.
fn highlight(p: &Painter, r: Rect, color: Color32) {
    let at = |x: f32, y: f32| pos2(r.min.x + x, r.min.y + y);
    let stroke = Stroke::new(1.3, color);
    p.add(Shape::closed_line(
        vec![at(10.0, 1.5), at(14.0, 5.5), at(8.5, 11.0), at(4.5, 7.0)],
        stroke,
    ));
    p.add(Shape::convex_polygon(
        vec![at(4.5, 7.0), at(8.5, 11.0), at(6.0, 12.5), at(3.0, 12.5)],
        color,
        Stroke::NONE,
    ));
}

/// "abc" over a check mark.
fn spelling(p: &Painter, r: Rect, color: Color32) {
    letters(p, r.center() - vec2(0.0, 4.5), "abc", 9.5, color);
    let at = |x: f32, y: f32| pos2(r.min.x + x, r.min.y + y);
    p.add(Shape::line(
        vec![at(4.0, 11.5), at(7.0, 14.5), at(12.5, 8.5)],
        Stroke::new(1.6, color),
    ));
}

fn indent(p: &Painter, r: Rect, dir: f32, color: Color32) {
    rules(p, r, &[2.5, 13.5], 1.5, 14.5, color);
    rules(p, r, &[6.2, 9.8], 8.5, 14.5, color);
    let tip = r.min.x + if dir > 0.0 { 5.5 } else { 2.0 };
    arrow_head(p, pos2(tip, r.center().y), vec2(dir, 0.0), color);
}

fn indent_less(p: &Painter, r: Rect, color: Color32) {
    indent(p, r, -1.0, color);
}

fn indent_more(p: &Painter, r: Rect, color: Color32) {
    indent(p, r, 1.0, color);
}

fn line_spacing(p: &Painter, r: Rect, color: Color32) {
    rules(p, r, &[3.0, 8.0, 13.0], 7.5, 14.5, color);
    let x = r.min.x + 3.5;
    line(p, pos2(x, r.min.y + 2.5), pos2(x, r.max.y - 2.5), color);
    arrow_head(p, pos2(x, r.min.y + 1.8), vec2(0.0, -1.0), color);
    arrow_head(p, pos2(x, r.max.y - 1.8), vec2(0.0, 1.0), color);
}

fn justify(p: &Painter, r: Rect, color: Color32) {
    rules(p, r, &[3.0, 6.5, 10.0, 13.5], 1.5, 14.5, color);
}
