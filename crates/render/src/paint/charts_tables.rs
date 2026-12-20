//! Tables, charts, and placeholders/draw cards.

use coursecraft_course::DashStyle;
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};

use crate::compose::{ResolvedOutline, ResolvedTextRun};

use super::apply_dim;
use super::shapes::paint_dashed_polyline;

pub(super) fn draw_image_placeholder(
    slide_painter: &Painter,
    screen_rect: Rect,
    scale: f32,
    label: &str,
    dimmed: bool,
    opacity: f32,
) {
    let bg = apply_dim(Color32::from_rgb(0xE0, 0xE0, 0xE0), dimmed, opacity);
    slide_painter.rect_filled(screen_rect, CornerRadius::ZERO, bg);
    let stroke_w = (1.0 * scale).max(1.0);
    let border_color = apply_dim(Color32::from_rgb(0xB0, 0xB0, 0xB0), dimmed, opacity);
    slide_painter.rect_stroke(
        screen_rect,
        CornerRadius::ZERO,
        Stroke::new(stroke_w, border_color),
        StrokeKind::Inside,
    );
    let font_size = (16.0 * scale).max(1.0);
    let font_id = crate::font::slide_font(slide_painter.ctx(), false, false, font_size);
    let text_color = apply_dim(Color32::from_rgb(0x60, 0x60, 0x60), dimmed, opacity);
    let galley = crate::text_layout::layout_with_text_language(
        slide_painter,
        label.to_string(),
        font_id,
        text_color,
        screen_rect.width().max(0.0),
    );
    let text_pos = pos2(
        screen_rect.center().x - galley.size().x * 0.5,
        screen_rect.center().y - galley.size().y * 0.5,
    );
    slide_painter.galley(text_pos, galley, text_color);
}

/// A web object on a host that cannot show pages: a card with a globe, the
/// source label and a line saying where the page does run.
pub(super) fn draw_web_placeholder(
    slide_painter: &Painter,
    screen_rect: Rect,
    scale: f32,
    label: &str,
    dimmed: bool,
    opacity: f32,
) {
    let palette = crate::design::palette(slide_painter.ctx());
    let bg = apply_dim(palette.panel, dimmed, opacity);
    let border = apply_dim(palette.border_strong, dimmed, opacity);
    let radius = CornerRadius::same((crate::design::RADIUS_MD * scale).clamp(0.0, 255.0) as u8);
    slide_painter.rect_filled(screen_rect, radius, bg);
    slide_painter.rect_stroke(
        screen_rect,
        radius,
        Stroke::new((1.0 * scale).max(1.0), border),
        StrokeKind::Inside,
    );

    let icon_color = apply_dim(palette.accent_text, dimmed, opacity);
    let icon_radius = (22.0 * scale).min(screen_rect.height() * 0.18).max(3.0);
    let icon_center = pos2(
        screen_rect.center().x,
        screen_rect.center().y - icon_radius - 12.0 * scale,
    );
    let stroke = Stroke::new((1.5 * scale).max(1.0), icon_color);
    slide_painter.circle_stroke(icon_center, icon_radius, stroke);
    slide_painter.line_segment(
        [
            pos2(icon_center.x - icon_radius, icon_center.y),
            pos2(icon_center.x + icon_radius, icon_center.y),
        ],
        stroke,
    );
    slide_painter.line_segment(
        [
            pos2(icon_center.x, icon_center.y - icon_radius),
            pos2(icon_center.x, icon_center.y + icon_radius),
        ],
        stroke,
    );
    let latitude = icon_radius * 0.45;
    slide_painter.line_segment(
        [
            pos2(icon_center.x - icon_radius * 0.95, icon_center.y - latitude),
            pos2(icon_center.x + icon_radius * 0.95, icon_center.y - latitude),
        ],
        stroke,
    );
    slide_painter.line_segment(
        [
            pos2(icon_center.x - icon_radius * 0.95, icon_center.y + latitude),
            pos2(icon_center.x + icon_radius * 0.95, icon_center.y + latitude),
        ],
        stroke,
    );

    let label_size = (15.0 * scale).max(1.0);
    let label_color = apply_dim(palette.text, dimmed, opacity);
    let label_font = crate::font::slide_font(slide_painter.ctx(), true, false, label_size);
    let label_galley = crate::text_layout::layout_with_text_language(
        slide_painter,
        label.to_owned(),
        label_font,
        label_color,
        screen_rect.width().max(0.0),
    );
    let label_pos = pos2(
        screen_rect.center().x - label_galley.size().x * 0.5,
        icon_center.y + icon_radius + 10.0 * scale,
    );
    slide_painter.galley(label_pos, label_galley.clone(), label_color);

    let note_size = (12.0 * scale).max(1.0);
    let note_color = apply_dim(palette.text_secondary, dimmed, opacity);
    let note_font = crate::font::slide_font(slide_painter.ctx(), false, false, note_size);
    let note_galley = crate::text_layout::layout_with_text_language(
        slide_painter,
        "Plays only in the published course".to_owned(),
        note_font,
        note_color,
        screen_rect.width().max(0.0),
    );
    let note_pos = pos2(
        screen_rect.center().x - note_galley.size().x * 0.5,
        label_pos.y + label_galley.size().y + 4.0 * scale,
    );
    slide_painter.galley(note_pos, note_galley, note_color);
}

/// A question-bank draw in the authoring view: a centred card naming how
/// many questions the slide draws from which bank.
pub(super) fn draw_draw_card(
    slide_painter: &Painter,
    screen_rect: Rect,
    scale: f32,
    text: &str,
    dimmed: bool,
    opacity: f32,
) {
    let palette = crate::design::palette(slide_painter.ctx());
    let bg = apply_dim(palette.raised, dimmed, opacity);
    let border = apply_dim(palette.border_strong, dimmed, opacity);
    let radius = CornerRadius::same((crate::design::RADIUS_LG * scale).clamp(0.0, 255.0) as u8);
    slide_painter.rect_filled(screen_rect, radius, bg);
    slide_painter.rect_stroke(
        screen_rect,
        radius,
        Stroke::new((1.5 * scale).max(1.0), border),
        StrokeKind::Inside,
    );

    let text_size = (18.0 * scale).max(1.0);
    let text_color = apply_dim(palette.text, dimmed, opacity);
    let text_font = crate::font::slide_font(slide_painter.ctx(), true, false, text_size);
    let galley = crate::text_layout::layout_with_text_language(
        slide_painter,
        text.to_owned(),
        text_font,
        text_color,
        screen_rect.width().max(0.0),
    );
    let text_pos = pos2(
        screen_rect.center().x - galley.size().x * 0.5,
        screen_rect.center().y - galley.size().y * 0.5,
    );
    slide_painter.galley(text_pos, galley, text_color);
}

/// Which anchor cell owns each slot of a resolved table grid.
pub(crate) fn table_owner_grid(
    table: &crate::compose::ResolvedTable,
) -> Vec<Vec<Option<(usize, usize)>>> {
    let columns = table.columns.len();
    let mut owners = vec![vec![None; columns]; table.rows.len()];
    for row in 0..table.rows.len() {
        for column in 0..columns {
            if owners
                .get(row)
                .and_then(|line| line.get(column))
                .is_some_and(Option::is_some)
            {
                continue;
            }
            let (row_span, col_span) = table
                .rows
                .get(row)
                .and_then(|line| line.cells.get(column))
                .map_or((1, 1), |cell| {
                    (
                        usize::from(cell.row_span.max(1)),
                        usize::from(cell.col_span.max(1)),
                    )
                });
            for covered_row in row..table.rows.len().min(row.saturating_add(row_span)) {
                for covered_column in column..columns.min(column.saturating_add(col_span)) {
                    if let Some(slot) = owners
                        .get_mut(covered_row)
                        .and_then(|line| line.get_mut(covered_column))
                        && slot.is_none()
                    {
                        *slot = Some((row, column));
                    }
                }
            }
        }
    }
    owners
}

pub(crate) fn fraction_rect(
    frame: Rect,
    col_offsets: &[(f32, f32)],
    row_offsets: &[(f32, f32)],
    row: usize,
    column: usize,
    row_span: usize,
    col_span: usize,
) -> Option<Rect> {
    let (left, _) = *col_offsets.get(column)?;
    let (_, right) = *col_offsets.get(column.saturating_add(col_span).saturating_sub(1))?;
    let (top, _) = *row_offsets.get(row)?;
    let (_, bottom) = *row_offsets.get(row.saturating_add(row_span).saturating_sub(1))?;
    let rect = Rect::from_min_max(
        pos2(
            frame.left() + left * frame.width(),
            frame.top() + top * frame.height(),
        ),
        pos2(
            frame.left() + right * frame.width(),
            frame.top() + bottom * frame.height(),
        ),
    );
    rect.is_positive().then_some(rect)
}

/// Paint one table: fills, then clipped cell text, then grid lines.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_table(
    painter: &Painter,
    screen_rect: Rect,
    scale: f32,
    table: &crate::compose::ResolvedTable,
    dimmed: bool,
    opacity: f32,
    theme_text_color: Color32,
    show_overflow: bool,
) {
    if !screen_rect.is_positive() || table.columns.is_empty() || table.rows.is_empty() {
        return;
    }
    let col_offsets = coursecraft_course::table_fraction_offsets(&table.columns);
    let heights: Vec<f32> = table.rows.iter().map(|row| row.height).collect();
    let row_offsets = coursecraft_course::table_fraction_offsets(&heights);
    let owners = table_owner_grid(table);
    // Cell edges draw last, over the table lines.
    let mut edges: Vec<(Rect, &[Option<ResolvedOutline>; 4])> = Vec::new();

    for (row_index, row) in table.rows.iter().enumerate() {
        for (column, cell) in row.cells.iter().enumerate() {
            let owner = owners
                .get(row_index)
                .and_then(|line| line.get(column))
                .copied()
                .flatten();
            if owner != Some((row_index, column)) {
                continue;
            }
            let Some(rect) = fraction_rect(
                screen_rect,
                &col_offsets,
                &row_offsets,
                row_index,
                column,
                usize::from(cell.row_span.max(1)),
                usize::from(cell.col_span.max(1)),
            ) else {
                continue;
            };
            if let Some(fill) = cell.fill {
                painter.rect_filled(rect, CornerRadius::ZERO, apply_dim(fill, dimmed, opacity));
            }
            if cell.edges.iter().any(Option::is_some) {
                edges.push((rect, &cell.edges));
            }
            let inner = cell_text_rect(rect, cell.margins, scale);
            if !inner.is_positive() {
                continue;
            }
            let dimmed_runs: Option<Vec<ResolvedTextRun>> = if dimmed || opacity < 1.0 {
                Some(
                    cell.text
                        .runs
                        .iter()
                        .map(|run| ResolvedTextRun {
                            color: apply_dim(run.color, dimmed, opacity),
                            highlight: run.highlight.map(|c| apply_dim(c, dimmed, opacity)),
                            underline_color: run
                                .underline_color
                                .map(|c| apply_dim(c, dimmed, opacity)),
                            ..run.clone()
                        })
                        .collect(),
                )
            } else {
                None
            };
            let effective_runs = dimmed_runs.as_deref().unwrap_or(&cell.text.runs);
            let laid = crate::text_layout::layout_text(
                painter.ctx(),
                inner,
                scale,
                effective_runs,
                &cell.text.paragraphs,
                cell.text.align,
                cell.text.valign,
                coursecraft_course::Autofit::None,
            );
            let cell_painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
            let fallback = apply_dim(theme_text_color, dimmed, opacity);
            for paragraph in &laid.paragraphs {
                crate::text_layout::paint_paragraph_backdrop(&cell_painter, paragraph);
                cell_painter.galley(paragraph.pos, paragraph.galley.clone(), fallback);
                crate::text_layout::paint_underlines(&cell_painter, paragraph, paragraph.pos);
                if let Some(marker) = &paragraph.marker {
                    crate::text_layout::paint_marker(&cell_painter, marker, fallback);
                }
            }
            if show_overflow
                && (laid.height > inner.height() + 0.5 || laid.width > inner.width() + 0.5)
            {
                let mark = (2.5 * scale).clamp(1.0, 8.0);
                let bottom = rect.right_bottom() - vec2(mark * 1.4, mark * 1.4);
                if bottom.x.is_finite() && bottom.y.is_finite() {
                    cell_painter.add(egui::Shape::convex_polygon(
                        vec![bottom, bottom + vec2(mark, 0.0), bottom + vec2(mark, -mark)],
                        fallback,
                        Stroke::NONE,
                    ));
                }
            }
        }
    }

    let line = |outline: &ResolvedOutline, color: Color32| {
        Stroke::new(
            (outline.width * scale).max(1.0),
            apply_dim(color, dimmed, opacity),
        )
    };
    // A border with a dash style or pattern draws as a dashed line, like a shape outline.
    let draw_line = |a: Pos2, b: Pos2, outline: &ResolvedOutline, stroke: Stroke| {
        if outline.dash == DashStyle::Solid && outline.dash_pattern.is_none() {
            painter.line_segment([a, b], stroke);
        } else {
            paint_dashed_polyline(painter, &[a, b], false, outline, stroke);
        }
    };
    if let Some(outer) = &table.outer {
        let stroke = line(outer, outer.color);
        if outer.dash == DashStyle::Solid && outer.dash_pattern.is_none() {
            painter.rect_stroke(screen_rect, CornerRadius::ZERO, stroke, StrokeKind::Inside);
        } else {
            let edge = screen_rect.shrink(stroke.width * 0.5);
            paint_dashed_polyline(
                painter,
                &[
                    edge.left_top(),
                    edge.right_top(),
                    edge.right_bottom(),
                    edge.left_bottom(),
                ],
                true,
                outer,
                stroke,
            );
        }
    }
    if let Some(inner) = &table.inner {
        let stroke = line(inner, inner.color);
        if !table.columns.is_empty() {
            for boundary in 1..table.columns.len() {
                let Some((_, x)) = col_offsets.get(boundary.saturating_sub(1)) else {
                    continue;
                };
                let x = screen_rect.left() + x * screen_rect.width();
                for (row_index, row) in table.rows.iter().enumerate() {
                    let left = owners
                        .get(row_index)
                        .and_then(|line| line.get(boundary.saturating_sub(1)))
                        .copied()
                        .flatten();
                    let right = owners
                        .get(row_index)
                        .and_then(|line| line.get(boundary))
                        .copied()
                        .flatten();
                    if left == right {
                        continue;
                    }
                    let Some((top, bottom)) = row_offsets.get(row_index) else {
                        continue;
                    };
                    let _ = row;
                    draw_line(
                        pos2(x, screen_rect.top() + top * screen_rect.height()),
                        pos2(x, screen_rect.top() + bottom * screen_rect.height()),
                        inner,
                        stroke,
                    );
                }
            }
        }
        for boundary in 1..table.rows.len() {
            let Some((_, y)) = row_offsets.get(boundary.saturating_sub(1)) else {
                continue;
            };
            let y = screen_rect.top() + y * screen_rect.height();
            for column in 0..table.columns.len() {
                let above = owners
                    .get(boundary.saturating_sub(1))
                    .and_then(|line| line.get(column))
                    .copied()
                    .flatten();
                let below = owners
                    .get(boundary)
                    .and_then(|line| line.get(column))
                    .copied()
                    .flatten();
                if above == below {
                    continue;
                }
                let Some((left, right)) = col_offsets.get(column) else {
                    continue;
                };
                draw_line(
                    pos2(screen_rect.left() + left * screen_rect.width(), y),
                    pos2(screen_rect.left() + right * screen_rect.width(), y),
                    inner,
                    stroke,
                );
            }
        }
    }
    paint_cell_edges(painter, &edges, scale, dimmed, opacity);
}

/// Draw each cell's own edges (top, right, bottom, left) over the table lines.
fn paint_cell_edges(
    painter: &Painter,
    edges: &[(Rect, &[Option<ResolvedOutline>; 4])],
    scale: f32,
    dimmed: bool,
    opacity: f32,
) {
    for (rect, sides) in edges {
        let corners = [
            (rect.left_top(), rect.right_top()),
            (rect.right_top(), rect.right_bottom()),
            (rect.right_bottom(), rect.left_bottom()),
            (rect.left_bottom(), rect.left_top()),
        ];
        for ((a, b), outline) in corners.into_iter().zip(sides.iter()) {
            let Some(outline) = outline else {
                continue;
            };
            let stroke = Stroke::new(
                (outline.width * scale).max(1.0),
                apply_dim(outline.color, dimmed, opacity),
            );
            if outline.dash == DashStyle::Solid && outline.dash_pattern.is_none() {
                painter.line_segment([a, b], stroke);
            } else {
                paint_dashed_polyline(painter, &[a, b], false, outline, stroke);
            }
        }
    }
}

/// The text area of a cell: its rectangle less the margins, which never
/// take more than half of either side.
pub(crate) fn cell_text_rect(rect: Rect, margins: [f32; 4], scale: f32) -> Rect {
    let [left, top, right, bottom] = margins.map(|m| m * scale);
    let half_w = rect.width() * 0.5;
    let half_h = rect.height() * 0.5;
    Rect::from_min_max(
        rect.min + vec2(left.min(half_w), top.min(half_h)),
        rect.max - vec2(right.min(half_w), bottom.min(half_h)),
    )
}
