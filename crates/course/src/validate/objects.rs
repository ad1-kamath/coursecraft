use std::collections::BTreeSet;

use crate::{Action, Course, Object, ObjectKind, ValueKind};

use super::questions::{coord_ok, extent_ok};
use super::{Ctx, check_font_name, ends_with_ignore_ascii_case, valid_name};

/// Describe what is wrong with an image crop, or `None` when it is a positive
/// window inside the source picture.
fn check_crop_values(crop: crate::CropRect) -> Option<&'static str> {
    let (x, y, w, h) = (crop.x, crop.y, crop.w, crop.h);
    if ![x, y, w, h].iter().all(|v| v.is_finite()) {
        return Some("crop values must be finite");
    }
    if x < 0.0 || y < 0.0 || x > 1.0 || y > 1.0 || w > 1.0 || h > 1.0 {
        return Some(
            "crop must be a window inside the source: x, y, w and h are fractions in 0..=1",
        );
    }
    if w <= 0.0 || h <= 0.0 {
        return Some("crop w and h must be greater than 0");
    }
    if x + w > 1.000_001 || y + h > 1.000_001 {
        return Some("crop runs past the source: x + w and y + h must be at most 1");
    }
    None
}

fn text_matches_runs(text: &str, runs: &[crate::TextRun]) -> bool {
    let mut rest = text;
    for run in runs {
        let Some(after) = rest.strip_prefix(run.text.as_str()) else {
            return false;
        };
        rest = after;
    }
    rest.is_empty()
}

/// Font sizes must be finite, positive, and at most [`crate::MAX_TEXT_SIZE`].
pub(super) fn check_font_size(cx: &mut Ctx<'_>, path: &str, size: f32) {
    if !size.is_finite() || size <= 0.0 || size > crate::MAX_TEXT_SIZE {
        cx.err_at(
            path,
            format!(
                "text size must be finite and within 0..={}",
                crate::MAX_TEXT_SIZE
            ),
        );
    }
}

fn check_text_runs(
    course: &Course,
    cx: &mut Ctx<'_>,
    expected_text: Option<&str>,
    runs: &[crate::TextRun],
) {
    if runs.is_empty() {
        return;
    }
    if runs.len() > 1000 {
        cx.err_at("runs", "text object has more than 1000 runs");
        if cx.should_stop() {
            return;
        }
    }
    let runs_bytes = runs
        .iter()
        .fold(0usize, |acc, r| acc.saturating_add(r.text.len()));
    if runs_bytes > super::MAX_VALIDATION_TEXT_BYTES {
        cx.err_at(
            "runs",
            format!(
                "text runs must total at most {} bytes",
                super::MAX_VALIDATION_TEXT_BYTES
            ),
        );
        if cx.should_stop() {
            return;
        }
    }
    cx.with_field("runs", |cx| {
        for (ri, run) in runs.iter().enumerate() {
            cx.with_index(ri, |cx| {
                if let Some(size) = run.size {
                    check_font_size(cx, "size", size);
                }
                if let Some(ref c) = run.color
                    && !c.is_valid()
                {
                    cx.err_at(
                        "color",
                        format!("color {:?} is not #RRGGBB or #RRGGBBAA", c.0),
                    );
                }
                if let Some(ref c) = run.highlight
                    && !c.is_valid()
                {
                    cx.err_at(
                        "highlight",
                        format!("highlight {:?} is not #RRGGBB or #RRGGBBAA", c.0),
                    );
                }
                if let Some(ref c) = run.underline_color
                    && !c.is_valid()
                {
                    cx.err_at(
                        "underline_color",
                        format!("underline_color {:?} is not #RRGGBB or #RRGGBBAA", c.0),
                    );
                }
                if !cx.skip_warnings
                    && let Some(font) = &run.font
                {
                    check_font_name(course, cx, font, "font");
                }
                if let Some(link) = &run.link
                    && !link.is_valid(course)
                {
                    let message = match link {
                        crate::Link::Url { url } => {
                            format!("link {url:?} must start with http://, https:// or mailto:")
                        }
                        crate::Link::Slide { slide } => {
                            format!("link target slide {slide:?} does not exist")
                        }
                    };
                    cx.err_at("link", message);
                }
            });
            if cx.should_stop() {
                return;
            }
        }
    });
    if !cx.skip_warnings
        && !cx.should_stop()
        && let Some(text) = expected_text
        && !text_matches_runs(text, runs)
    {
        cx.warn_at("text", "text does not match the concatenation of runs");
    }
}

/// Paragraph formatting is bounded; the runtime clamps hostile values, but a
/// loaded file should say what is wrong.
pub(super) fn check_paragraphs(cx: &mut Ctx<'_>, paragraphs: &[crate::Paragraph]) {
    if paragraphs.is_empty() {
        return;
    }
    cx.with_field("paragraphs", |cx| {
        for (i, paragraph) in paragraphs.iter().enumerate() {
            cx.with_index(i, |cx| {
                if paragraph.level > 4 {
                    cx.err_at("level", "paragraph level must be within 0..=4");
                }
                if !paragraph.line_spacing.is_finite()
                    || !(0.8..=3.0).contains(&paragraph.line_spacing)
                {
                    cx.err_at(
                        "line_spacing",
                        "line_spacing must be finite and within 0.8..=3",
                    );
                }
                if let Some(height) = paragraph.line_height
                    && (!height.px().is_finite()
                        || !(1.0..=crate::LineHeight::MAX).contains(&height.px()))
                {
                    cx.err_at(
                        "line_height",
                        "line_height must be finite and within 1..=400",
                    );
                }
                for (name, value) in [
                    ("space_before", paragraph.space_before),
                    ("space_after", paragraph.space_after),
                ] {
                    if !value.is_finite() || !(0.0..=crate::MAX_PARAGRAPH_SPACING).contains(&value) {
                        cx.err_at(name, format!("{name} must be finite and within 0..=200"));
                    }
                }
                if let Some(color) = &paragraph.bullet_color
                    && !color.is_valid()
                {
                    cx.err_at("bullet_color", "bullet_color must be a valid hex colour");
                }
                if let Some(size) = paragraph.bullet_size
                    && (!size.is_finite() || !(1.0..=crate::MAX_TEXT_SIZE).contains(&size))
                {
                    cx.err_at(
                        "bullet_size",
                        "bullet_size must be finite and within 1..=400",
                    );
                }
                if paragraph.bullet.as_ref().is_some_and(|b| b.len() > crate::BULLET_MAX_BYTES) {
                    cx.warn_at(
                        "bullet",
                        format!(
                            "a bullet glyph longer than {} bytes is cut short when drawn",
                            crate::BULLET_MAX_BYTES
                        ),
                    );
                }
                if let Some(scale) = paragraph.bullet_scale
                    && (!scale.is_finite()
                        || !(crate::BULLET_SCALE_MIN..=crate::BULLET_SCALE_MAX).contains(&scale))
                {
                    cx.err_at(
                        "bullet_scale",
                        "bullet_scale must be finite and within 0.25..=4",
                    );
                }
                if let Some(margin) = paragraph.margin_left
                    && (!margin.is_finite() || !(0.0..=crate::PARAGRAPH_MARGIN_MAX).contains(&margin))
                {
                    cx.err_at(
                        "margin_left",
                        "margin_left must be finite and within 0..=2000",
                    );
                }
                if let Some(indent) = paragraph.indent
                    && (!indent.is_finite()
                        || !(-crate::PARAGRAPH_MARGIN_MAX..=crate::PARAGRAPH_MARGIN_MAX)
                            .contains(&indent))
                {
                    cx.err_at("indent", "indent must be finite and within -2000..=2000");
                }
                if let Some(icon) = &paragraph.bullet_icon {
                    cx.with_field("bullet_icon", |cx| {
                        check_icon_name_and_path(cx, &icon.name, &icon.path);
                    });
                    if paragraph.bullet.is_some() {
                        cx.warn_at(
                            "bullet",
                            "bullet and bullet_icon are both set; the icon is drawn",
                        );
                    }
                }
                if paragraph.start_at == Some(0) {
                    cx.err_at("start_at", "start_at must be at least 1");
                }
                if paragraph.start_at.is_some_and(|n| n > 99_999) {
                    cx.warn_at(
                        "start_at",
                        "start_at above 99999 is outside the editor range; Roman numbering falls back to digits above 3999",
                    );
                }
                if paragraph.tab_stops.len() > crate::MAX_TAB_STOPS {
                    cx.err_at(
                        "tab_stops",
                        format!("tab_stops must have at most {} entries", crate::MAX_TAB_STOPS),
                    );
                }
                for stop in &paragraph.tab_stops {
                    if !stop.pos.is_finite() || !(0.0..=crate::MAX_TAB_POS).contains(&stop.pos) {
                        cx.err_at(
                            "tab_stops",
                            format!("tab_stop pos must be finite and within 0..={}", crate::MAX_TAB_POS),
                        );
                        break;
                    }
                }
                if let Some(interval) = paragraph.default_tab_stop
                    && (!interval.is_finite()
                        || !(crate::MIN_TAB_INTERVAL..=crate::MAX_TAB_INTERVAL)
                            .contains(&interval))
                {
                    cx.err_at(
                        "default_tab_stop",
                        format!(
                            "default_tab_stop must be finite and within {}..={}",
                            crate::MIN_TAB_INTERVAL,
                            crate::MAX_TAB_INTERVAL
                        ),
                    );
                }
            });
            if cx.should_stop() {
                return;
            }
        }
    });
}

fn check_fill_style(cx: &mut Ctx<'_>, style: &crate::FillStyle) {
    check_fill_style_at(cx, "fill_style", style);
}

/// Check a fill style reported under `field` (`fill_style` on objects,
/// `background_fill` on slides and masters).
pub(super) fn check_fill_style_at(cx: &mut Ctx<'_>, field: &'static str, style: &crate::FillStyle) {
    cx.with_field(field, |cx| match style {
        crate::FillStyle::Linear { angle, stops } => {
            if !angle.is_finite() || !(0.0..360.0).contains(angle) {
                cx.err_at(
                    "angle",
                    "gradient angle must be a finite number of degrees in 0..360",
                );
            }
            if !cx.should_stop() {
                check_gradient_stops(cx, stops);
            }
        }
        crate::FillStyle::Radial { center, stops } => {
            if !center.iter().all(|value| value.is_finite())
                || !(0.0..=1.0).contains(&center[0])
                || !(0.0..=1.0).contains(&center[1])
            {
                cx.err_at(
                    "center",
                    "radial gradient centre must be finite fractions within 0..=1",
                );
            }
            if !cx.should_stop() {
                check_gradient_stops(cx, stops);
            }
        }
        crate::FillStyle::Picture { src, .. } => {
            if src.trim().is_empty() {
                cx.warn_at(
                    "src",
                    "picture fill has no image; the solid fill is drawn instead",
                );
            } else if !is_safe_relative_path(src) {
                cx.err_at(
                    "src",
                    format!("picture fill path {src:?} must be a safe relative path"),
                );
            }
        }
        crate::FillStyle::Pattern { preset, fg, bg } => {
            if preset.trim().is_empty() {
                cx.warn_at(
                    "preset",
                    "pattern fill has no preset name; falling back to default pattern",
                );
            }
            if !fg.is_valid() {
                cx.err_at(
                    "fg",
                    format!("color {:?} is not #RRGGBB or #RRGGBBAA", fg.0),
                );
            }
            if !bg.is_valid() {
                cx.err_at(
                    "bg",
                    format!("color {:?} is not #RRGGBB or #RRGGBBAA", bg.0),
                );
            }
        }
    });
}

fn check_gradient_stops(cx: &mut Ctx<'_>, stops: &[crate::GradientStop]) {
    if !(2..=crate::MAX_GRADIENT_STOPS).contains(&stops.len()) {
        cx.err_at(
            "stops",
            format!(
                "a gradient needs 2 to {} stops, found {}",
                crate::MAX_GRADIENT_STOPS,
                stops.len()
            ),
        );
    }
    if stops.is_empty() || cx.should_stop() {
        return;
    }
    cx.with_field("stops", |cx| {
        for (i, stop) in stops.iter().enumerate() {
            cx.with_index(i, |cx| {
                if !stop.color.is_valid() {
                    cx.err_at(
                        "color",
                        format!("color {:?} is not #RRGGBB or #RRGGBBAA", stop.color.0),
                    );
                }
                if !stop.position.is_finite() || !(0.0..=1.0).contains(&stop.position) {
                    cx.err_at(
                        "position",
                        "gradient stop position must be finite and within 0..=1",
                    );
                }
            });
            if cx.should_stop() {
                return;
            }
        }
    });
}

/// An icon's library name and SVG path data (shared by icon objects and icon bullets).
fn check_icon_name_and_path(cx: &mut Ctx<'_>, name: &str, path: &str) {
    if name.is_empty()
        || name.len() > crate::ICON_MAX_NAME
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        cx.err_at(
            "name",
            format!(
                "icon name must be 1..={} characters of a-z, 0-9 and _",
                crate::ICON_MAX_NAME
            ),
        );
    }
    if path.trim().is_empty() || path.len() > crate::ICON_MAX_PATH {
        cx.err_at(
            "path",
            format!(
                "icon path must be non-empty and at most {} bytes",
                crate::ICON_MAX_PATH
            ),
        );
    } else if !path
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b" \t\r\n,.-+".contains(&b))
    {
        cx.err_at(
            "path",
            "icon path may only hold SVG path commands and numbers",
        );
    }
}

/// An icon's name, path data, colours and background (see course-model.md › Icons).
fn check_icon(
    cx: &mut Ctx<'_>,
    name: &str,
    path: &str,
    fill: &crate::Color,
    outline: Option<&crate::Outline>,
    background: Option<&crate::IconBackground>,
) {
    check_icon_name_and_path(cx, name, path);
    if !fill.is_valid() {
        cx.err_at(
            "fill",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", fill.0),
        );
    }
    if let Some(outline) = outline {
        cx.with_field("outline", |cx| check_outline(cx, outline));
    }
    if let Some(background) = background {
        cx.with_field("background", |cx| {
            if !background.fill.is_valid() {
                cx.err_at(
                    "fill",
                    format!("color {:?} is not #RRGGBB or #RRGGBBAA", background.fill.0),
                );
            }
            if !background.padding.is_finite()
                || !(0.0..=crate::ICON_MAX_PADDING).contains(&background.padding)
            {
                cx.err_at(
                    "padding",
                    format!(
                        "icon background padding must be finite and within 0..={}",
                        crate::ICON_MAX_PADDING
                    ),
                );
            }
            if let Some(outline) = &background.outline {
                cx.with_field("outline", |cx| check_outline(cx, outline));
            }
        });
    }
}

pub(super) fn check_outline(cx: &mut Ctx<'_>, outline: &crate::Outline) {
    if !outline.color.is_valid() {
        cx.err_at(
            "color",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", outline.color.0),
        );
    }
    if !outline.width.is_finite() || !(0.0..=crate::MAX_OUTLINE_WIDTH).contains(&outline.width) {
        cx.err_at("width", "outline width must be finite and within 0..=50");
    }
    check_dash_pattern(cx, outline.dash_pattern.as_deref());
    check_miter_limit(cx, outline.miter_limit);
}

fn check_shape_outline_and_text(
    course: &Course,
    cx: &mut Ctx<'_>,
    shape: crate::ShapeKind,
    outline: Option<&crate::Outline>,
    text: Option<&crate::ShapeText>,
) {
    if outline.is_none() && text.is_none() {
        return;
    }
    cx.with_field("kind", |cx| {
        if let Some(outline) = outline {
            cx.with_field("outline", |cx| {
                if !crate::shape_allows_text(shape) {
                    cx.err("line shapes cannot carry an outline");
                }
                check_outline(cx, outline);
            });
            if cx.should_stop() {
                return;
            }
        }
        if let Some(text) = text {
            cx.with_field("text", |cx| {
                if !crate::shape_allows_text(shape) {
                    cx.err("line shapes cannot carry text");
                }
                check_shape_text(course, cx, text);
            });
        }
    });
}

/// The text inside a shape or path: style colour, font, insets, runs and paragraphs.
fn check_shape_text(course: &Course, cx: &mut Ctx<'_>, text: &crate::ShapeText) {
    if text.text.len() > super::MAX_VALIDATION_TEXT_BYTES {
        cx.err_at(
            "text",
            format!(
                "text must be at most {} bytes",
                super::MAX_VALIDATION_TEXT_BYTES
            ),
        );
    }
    if !text.style.color.is_valid() {
        cx.err_at(
            "style/color",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", text.style.color.0),
        );
    }
    check_font_size(cx, "style/size", text.style.size);
    check_font_name(course, cx, &text.style.font, "style/font");
    check_insets(cx, text.style.insets.as_ref());
    check_text_style_extras(cx, "style", &text.style);
    if !cx.should_stop() {
        check_text_runs(course, cx, Some(&text.text), &text.runs);
    }
    if !cx.should_stop() {
        check_paragraphs(cx, &text.paragraphs);
    }
}

/// Validate `underline_color`, `columns`, and `column_gap` on a [`crate::TextStyle`].
pub(super) fn check_text_style_extras(cx: &mut Ctx<'_>, prefix: &str, style: &crate::TextStyle) {
    if let Some(ref c) = style.underline_color
        && !c.is_valid()
    {
        cx.err_at(
            &format!("{prefix}/underline_color"),
            format!("underline_color {:?} is not #RRGGBB or #RRGGBBAA", c.0),
        );
    }
    if !(1..=crate::MAX_TEXT_COLUMNS).contains(&style.columns) {
        cx.err_at(
            &format!("{prefix}/columns"),
            format!("columns must be within 1..={}", crate::MAX_TEXT_COLUMNS),
        );
    }
    if let Some(gap) = style.column_gap
        && (!gap.is_finite() || !(0.0..=crate::MAX_COLUMN_GAP).contains(&gap))
    {
        cx.err_at(
            &format!("{prefix}/column_gap"),
            format!(
                "column_gap must be finite and within 0..={}",
                crate::MAX_COLUMN_GAP
            ),
        );
    }
}

/// Insets must be finite and within `0..=MAX_OBJECT_FRAME_SIZE`.
pub(super) fn check_insets(cx: &mut Ctx<'_>, insets: Option<&crate::TextInsets>) {
    check_insets_at(cx, "style/insets", insets);
}

pub(super) fn check_insets_at(cx: &mut Ctx<'_>, prefix: &str, insets: Option<&crate::TextInsets>) {
    let Some(insets) = insets else {
        return;
    };
    for (name, value) in [
        ("left", insets.left),
        ("top", insets.top),
        ("right", insets.right),
        ("bottom", insets.bottom),
    ] {
        if !value.is_finite() || !(0.0..=crate::MAX_OBJECT_FRAME_SIZE).contains(&value) {
            cx.err_at(
                &format!("{prefix}/{name}"),
                format!(
                    "inset {name} must be finite and within 0..={}",
                    crate::MAX_OBJECT_FRAME_SIZE
                ),
            );
        }
    }
}

fn check_path(course: &Course, cx: &mut Ctx<'_>, path: &crate::Path) {
    cx.with_field("kind", |cx| {
        cx.with_field("path", |cx| {
            let count = path.points.len();
            if count < crate::PATH_MIN_POINTS {
                cx.err_at(
                    "points",
                    format!("a path needs at least {} points", crate::PATH_MIN_POINTS),
                );
            }
            if count > crate::PATH_MAX_POINTS {
                cx.err_at(
                    "points",
                    format!("a path may have at most {} points", crate::PATH_MAX_POINTS),
                );
            }
            if !cx.should_stop() && !path.points.is_empty() {
                cx.with_field("points", |cx| {
                    for (i, point) in path.points.iter().enumerate() {
                        if !point.is_valid() {
                            cx.with_index(i, |cx| {
                                cx.err("path points must be finite fractions within 0..=1");
                            });
                            if cx.should_stop() {
                                return;
                            }
                        }
                    }
                });
            }
            if cx.should_stop() {
                return;
            }
            if path.fill.is_some() && !path.closed {
                cx.err_at("fill", "a path may only have a fill when it is closed");
            }
            if path.fill_style.is_some() && !path.closed {
                cx.err_at(
                    "fill_style",
                    "a path may only have a fill_style when it is closed",
                );
            }
            if let Some(fill) = &path.fill
                && !fill.is_valid()
            {
                cx.err_at(
                    "fill",
                    format!("color {:?} is not #RRGGBB or #RRGGBBAA", fill.0),
                );
            }
            if let Some(fill_style) = &path.fill_style {
                check_fill_style(cx, fill_style);
            }
            cx.with_field("subpaths", |cx| {
                for (i, sub) in path.subpaths.iter().enumerate() {
                    cx.with_index(i, |cx| {
                        if !(crate::PATH_MIN_POINTS..=crate::PATH_MAX_POINTS)
                            .contains(&sub.points.len())
                        {
                            cx.err_at(
                                "points",
                                format!(
                                    "a subpath needs {}..={} points",
                                    crate::PATH_MIN_POINTS,
                                    crate::PATH_MAX_POINTS
                                ),
                            );
                        } else if sub.points.iter().any(|point| !point.is_valid()) {
                            cx.err_at(
                                "points",
                                "path points must be finite fractions within 0..=1",
                            );
                        }
                    });
                    if cx.should_stop() {
                        return;
                    }
                }
            });
            if let Some(text) = &path.text {
                cx.with_field("text", |cx| check_shape_text(course, cx, text));
            }
            cx.with_field("outline", |cx| {
                check_outline(cx, &path.outline);
            });
            for (end, glue) in [
                ("start_glue", &path.start_glue),
                ("end_glue", &path.end_glue),
            ] {
                if let Some(glue) = glue
                    && glue.object.is_empty()
                {
                    cx.with_field(end, |cx| cx.err_at("object", "glue needs an object id"));
                }
            }
        });
    });
}

/// The first merged cell (row, column) whose span covers a cell that another
/// merge owns. Spans past the table edge are reported elsewhere.
fn overlapping_merge(rows: &[crate::TableRow], columns: usize) -> Option<(usize, usize)> {
    let owners = crate::table_cell_owners(rows, columns);
    for (row, line) in rows.iter().enumerate() {
        for (column, cell) in line.cells.iter().enumerate() {
            if owners
                .get(row)
                .and_then(|o| o.get(column))
                .copied()
                .flatten()
                != Some((row, column))
            {
                continue;
            }
            let row_end = rows
                .len()
                .min(row.saturating_add(usize::from(cell.row_span.max(1))));
            let column_end = columns.min(column.saturating_add(usize::from(cell.col_span.max(1))));
            for covered_row in row..row_end {
                for covered_column in column..column_end {
                    let owner = owners
                        .get(covered_row)
                        .and_then(|o| o.get(covered_column))
                        .copied()
                        .flatten();
                    if owner != Some((row, column)) {
                        return Some((row, column));
                    }
                }
            }
        }
    }
    None
}

fn check_table_cell(
    course: &Course,
    cx: &mut Ctx<'_>,
    index: usize,
    column: usize,
    rows_len: usize,
    cols_len: usize,
    cell: &crate::TableCell,
) {
    if cell.row_span == 0 || cell.col_span == 0 {
        cx.err("cell spans must be at least 1");
    }
    if index.saturating_add(usize::from(cell.row_span)) > rows_len {
        cx.err_at("row_span", "row span runs past the last row");
    }
    if column.saturating_add(usize::from(cell.col_span)) > cols_len {
        cx.err_at("col_span", "column span runs past the last column");
    }
    if let Some(fill) = &cell.fill
        && !fill.is_valid()
    {
        cx.err_at(
            "fill",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", fill.0),
        );
    }
    if !cell.style.color.is_valid() {
        cx.err_at(
            "style/color",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", cell.style.color.0),
        );
    }
    check_font_size(cx, "style/size", cell.style.size);
    check_font_name(course, cx, &cell.style.font, "style/font");
    check_insets(cx, cell.style.insets.as_ref());
    check_text_style_extras(cx, "style", &cell.style);
    for (name, edge) in ["top", "right", "bottom", "left"]
        .into_iter()
        .zip(cell.borders.sides())
    {
        let Some(outline) = edge else {
            continue;
        };
        cx.with_field("borders", |cx| {
            cx.with_field(name, |cx| check_table_line(cx, outline));
        });
    }
    if let Some(m) = &cell.margins
        && ![m.left, m.top, m.right, m.bottom]
            .iter()
            .all(|v| v.is_finite() && (0.0..=crate::MAX_CELL_MARGIN).contains(v))
    {
        cx.err_at(
            "margins",
            format!(
                "cell margins must be finite and within 0..={}",
                crate::MAX_CELL_MARGIN
            ),
        );
    }
    if !cx.should_stop() {
        check_text_runs(course, cx, Some(&cell.text), &cell.runs);
    }
    if !cx.should_stop() {
        check_paragraphs(cx, &cell.paragraphs);
    }
}

/// One table line: a valid colour and a width within `0..=50`.
fn check_table_line(cx: &mut Ctx<'_>, outline: &crate::Outline) {
    if !outline.color.is_valid() {
        cx.err_at(
            "color",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", outline.color.0),
        );
    }
    if !outline.width.is_finite() || !(0.0..=crate::MAX_OUTLINE_WIDTH).contains(&outline.width) {
        cx.err_at("width", "border width must be finite and within 0..=50");
    }
    check_dash_pattern(cx, outline.dash_pattern.as_deref());
}

fn check_table(
    course: &Course,
    cx: &mut Ctx<'_>,
    columns: &[f32],
    rows: &[crate::TableRow],
    borders: &crate::TableBorders,
) {
    cx.with_field("kind", |cx| {
        if columns.is_empty() || columns.len() > crate::TABLE_MAX_AXIS {
            cx.err_at(
                "columns",
                format!("a table needs 1..={} columns", crate::TABLE_MAX_AXIS),
            );
        }
        if rows.is_empty() || rows.len() > crate::TABLE_MAX_AXIS {
            cx.err_at(
                "rows",
                format!("a table needs 1..={} rows", crate::TABLE_MAX_AXIS),
            );
        }
        if rows.len().saturating_mul(columns.len()) > crate::TABLE_MAX_CELLS {
            cx.err(format!(
                "a table may have at most {} cells",
                crate::TABLE_MAX_CELLS
            ));
        }
        let sum = |values: &[f32]| -> f32 { values.iter().copied().sum() };
        if !columns
            .iter()
            .all(|value| value.is_finite() && *value > 0.0)
            || (sum(columns) - 1.0).abs() > 0.01
        {
            cx.err_at(
                "columns",
                "column widths must be finite fractions summing to 1",
            );
        }
        if cx.should_stop() {
            return;
        }
        if !cx.skip_warnings
            && rows.iter().all(|row| row.cells.len() == columns.len())
            && let Some((row, column)) = overlapping_merge(rows, columns.len())
        {
            cx.warn_at(
                "rows",
                format!(
                    "the merged cell at row {row}, column {column} overlaps another merged cell"
                ),
            );
        }
        cx.with_field("rows", |cx| {
            for (index, row) in rows.iter().enumerate() {
                cx.with_index(index, |cx| {
                    if !row.height.is_finite() || row.height <= 0.0 {
                        cx.err_at("height", "row height must be a finite fraction above 0");
                    }
                    if row.cells.len() != columns.len() {
                        cx.err_at(
                            "cells",
                            format!(
                                "row {index} has {} cells but the table has {} columns",
                                row.cells.len(),
                                columns.len()
                            ),
                        );
                    }
                    if cx.should_stop() {
                        return;
                    }
                    cx.with_field("cells", |cx| {
                        for (column, cell) in row.cells.iter().enumerate() {
                            cx.with_index(column, |cx| {
                                check_table_cell(
                                    course,
                                    cx,
                                    index,
                                    column,
                                    rows.len(),
                                    columns.len(),
                                    cell,
                                );
                            });
                            if cx.should_stop() {
                                return;
                            }
                        }
                    });
                });
                if cx.should_stop() {
                    return;
                }
            }
        });
        if cx.should_stop() {
            return;
        }
        if row_heights_sum(rows)
            && (rows.iter().map(|row| row.height).sum::<f32>() - 1.0).abs() > 0.01
        {
            cx.err_at("rows", "row heights must be finite fractions summing to 1");
        }
        if borders.outer.is_some() || borders.inner.is_some() {
            cx.with_field("borders", |cx| {
                for (name, outline) in [("outer", &borders.outer), ("inner", &borders.inner)] {
                    let Some(outline) = outline else {
                        continue;
                    };
                    cx.with_field(name, |cx| {
                        if !outline.color.is_valid() {
                            cx.err_at(
                                "color",
                                format!("color {:?} is not #RRGGBB or #RRGGBBAA", outline.color.0),
                            );
                        }
                        if !outline.width.is_finite()
                            || !(0.0..=crate::MAX_OUTLINE_WIDTH).contains(&outline.width)
                        {
                            cx.err_at("width", "border width must be finite and within 0..=50");
                        }
                        check_dash_pattern(cx, outline.dash_pattern.as_deref());
                        check_miter_limit(cx, outline.miter_limit);
                    });
                    if cx.should_stop() {
                        return;
                    }
                }
            });
        }
    });
}

fn check_miter_limit(cx: &mut Ctx<'_>, limit: Option<f32>) {
    let Some(limit) = limit else {
        return;
    };
    if !limit.is_finite() || !(1.0..=100.0).contains(&limit) {
        cx.err_at(
            "miter_limit",
            "miter limit must be finite and within 1..=100",
        );
    }
}

fn check_dash_pattern(cx: &mut Ctx<'_>, pattern: Option<&[f32]>) {
    let Some(pattern) = pattern else {
        return;
    };
    if pattern.is_empty() || pattern.len() > 32 || pattern.len() % 2 != 0 {
        cx.err_at(
            "dash_pattern",
            "dash_pattern must have an even number of entries between 2 and 32",
        );
        return;
    }
    if pattern
        .iter()
        .any(|v| !v.is_finite() || *v <= 0.0 || *v > 100.0)
    {
        cx.err_at(
            "dash_pattern",
            "dash_pattern entries must be finite and within (0, 100]",
        );
    }
}

/// True when every row height is finite and positive, so the sum warning is
/// only useful when each row can be measured.
fn row_heights_sum(rows: &[crate::TableRow]) -> bool {
    !rows.is_empty()
        && rows
            .iter()
            .all(|row| row.height.is_finite() && row.height > 0.0)
}

pub(super) fn check_shadow(cx: &mut Ctx<'_>, shadow: &crate::Shadow) {
    if !shadow.color.is_valid() {
        cx.err_at(
            "color",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", shadow.color.0),
        );
    }
    if ![shadow.offset_x, shadow.offset_y]
        .iter()
        .all(|v| v.is_finite())
        || !(-crate::MAX_SHADOW_OFFSET..=crate::MAX_SHADOW_OFFSET).contains(&shadow.offset_x)
        || !(-crate::MAX_SHADOW_OFFSET..=crate::MAX_SHADOW_OFFSET).contains(&shadow.offset_y)
    {
        cx.err("shadow offsets must be finite and within -200..=200");
    }
    if !shadow.blur.is_finite() || !(0.0..=crate::MAX_SHADOW_BLUR).contains(&shadow.blur) {
        cx.err_at("blur", "shadow blur must be finite and within 0..=100");
    }
}

fn check_picture_adjust(cx: &mut Ctx<'_>, adjust: &crate::PictureAdjust) {
    let limit = crate::PICTURE_ADJUST_LIMIT;
    for (name, value) in [
        ("brightness", adjust.brightness),
        ("contrast", adjust.contrast),
    ] {
        if !value.is_finite() || !(-limit..=limit).contains(&value) {
            cx.err_at(
                name,
                format!("picture {name} must be a finite number in -1..=1"),
            );
        }
    }
    if let crate::Recolor::Duotone { color } = &adjust.recolor
        && !color.is_valid()
    {
        cx.err_at(
            "recolor/color",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", color.0),
        );
    }
}

pub(super) fn check_reflection(cx: &mut Ctx<'_>, reflection: &crate::Reflection) {
    let (min_size, max_size) = crate::REFLECTION_SIZE_RANGE;
    let checks = [
        ("size", reflection.size, min_size, max_size),
        ("opacity", reflection.opacity, 0.0, 1.0),
        ("gap", reflection.gap, 0.0, crate::MAX_REFLECTION_GAP),
        ("blur", reflection.blur, 0.0, crate::MAX_REFLECTION_BLUR),
    ];
    for (name, value, min, max) in checks {
        if !value.is_finite() || !(min..=max).contains(&value) {
            cx.err_at(
                name,
                format!("reflection {name} must be a finite number in {min}..={max}"),
            );
        }
    }
}

fn check_picture_effects(
    cx: &mut Ctx<'_>,
    reflection: Option<&crate::Reflection>,
    soft: Option<f32>,
) {
    if let Some(reflection) = reflection {
        cx.with_field("kind", |cx| {
            cx.with_field("reflection", |cx| check_reflection(cx, reflection));
        });
    }
    if let Some(width) = soft
        && (!width.is_finite() || !(0.0..=crate::MAX_SOFT_EDGE).contains(&width))
    {
        cx.err_at(
            "kind/soft_edge",
            format!(
                "soft edge must be a finite number in 0..={}",
                crate::MAX_SOFT_EDGE
            ),
        );
    }
}

pub(super) fn check_effect_3d(cx: &mut Ctx<'_>, effect: Option<&crate::Effect3d>) {
    check_effect_3d_at(cx, "kind/effect_3d", effect);
}

pub(super) fn check_effect_3d_at(cx: &mut Ctx<'_>, prefix: &str, effect: Option<&crate::Effect3d>) {
    let Some(effect) = effect else {
        return;
    };
    let max_tilt = crate::MAX_3D_TILT;
    let numbers = [
        ("rot_x", effect.rot_x, -max_tilt, max_tilt),
        ("rot_y", effect.rot_y, -max_tilt, max_tilt),
        (
            "perspective",
            effect.perspective,
            0.0,
            crate::MAX_3D_PERSPECTIVE,
        ),
        ("depth", effect.depth, 0.0, crate::MAX_3D_DEPTH),
    ];
    for (name, value, min, max) in numbers {
        if !value.is_finite() || !(min..=max).contains(&value) {
            cx.err_at(
                &format!("{prefix}/{name}"),
                format!("3-D {name} must be a finite number in {min}..={max}"),
            );
        }
    }
    if let Some(color) = &effect.depth_color
        && !color.is_valid()
    {
        cx.err_at(
            &format!("{prefix}/depth_color"),
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", color.0),
        );
    }
    if let Some(bevel) = &effect.bevel {
        for (name, value) in [("width", bevel.width), ("height", bevel.height)] {
            if !value.is_finite() || !(0.0..=crate::MAX_BEVEL_SIZE).contains(&value) {
                cx.err_at(
                    &format!("{prefix}/bevel/{name}"),
                    format!(
                        "bevel {name} must be a finite number in 0..={}",
                        crate::MAX_BEVEL_SIZE
                    ),
                );
            }
        }
    }
}

fn check_picture_frame(cx: &mut Ctx<'_>, frame: &crate::PictureFrame) {
    for (name, color) in [("color", &frame.color), ("accent", &frame.accent)] {
        if let Some(color) = color
            && !color.is_valid()
        {
            cx.err_at(
                name,
                format!("color {:?} is not #RRGGBB or #RRGGBBAA", color.0),
            );
        }
    }
    let (low, high) = crate::FRAME_THICKNESS_RANGE;
    if !frame.thickness.is_finite() || !(low..=high).contains(&frame.thickness) {
        cx.err_at(
            "thickness",
            format!("frame thickness must be a finite number in {low}..={high}"),
        );
    }
}

pub(super) fn check_glow(cx: &mut Ctx<'_>, glow: &crate::Glow) {
    if !glow.color.is_valid() {
        cx.err_at(
            "color",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", glow.color.0),
        );
    }
    if !glow.size.is_finite() || !(0.0..=crate::MAX_GLOW_SIZE).contains(&glow.size) {
        cx.err_at("size", "glow size must be finite and within 0..=100");
    }
}

fn check_object_effects(cx: &mut Ctx<'_>, o: &Object) {
    if !o.opacity.is_finite() || !(0.0..=1.0).contains(&o.opacity) {
        cx.err_at("opacity", "opacity must be a finite number in 0..=1");
    }
    if let Some(shadow) = &o.shadow {
        cx.with_field("shadow", |cx| check_shadow(cx, shadow));
    }
    if let Some(glow) = &o.glow {
        cx.with_field("glow", |cx| check_glow(cx, glow));
    }
}

fn check_input_variable(course: &Course, cx: &mut Ctx<'_>, variable: &str, kind: ValueKind) {
    match course.variable(variable) {
        None => cx.err_at(
            "kind/variable",
            format!("input variable {variable:?} does not exist"),
        ),
        Some(def) if def.value.kind() != kind => cx.err_at(
            "kind/variable",
            format!(
                "input variable {variable:?} is {:?}, but this input needs {kind:?}",
                def.value.kind()
            ),
        ),
        Some(_) => {}
    }
}

fn check_input_object(course: &Course, cx: &mut Ctx<'_>, kind: &ObjectKind) {
    match kind {
        ObjectKind::TextEntry {
            variable,
            max_chars,
            ..
        } => {
            check_input_variable(course, cx, variable, ValueKind::Text);
            if *max_chars > crate::MAX_INPUT_CHARS {
                cx.err_at(
                    "kind/max_chars",
                    format!(
                        "text entry max_chars must be at most {}",
                        crate::MAX_INPUT_CHARS
                    ),
                );
            }
        }
        ObjectKind::Slider {
            variable,
            min,
            max,
            step,
            ..
        }
        | ObjectKind::Dial {
            variable,
            min,
            max,
            step,
            ..
        } => {
            check_input_variable(course, cx, variable, ValueKind::Number);
            if !min.is_finite() || !max.is_finite() || min >= max {
                cx.err_at(
                    "kind",
                    "slider/dial min and max must be finite and min must be less than max",
                );
            }
            if !step.is_finite() || *step < 0.0 {
                cx.err_at(
                    "kind/step",
                    "slider/dial step must be finite and at least 0",
                );
            }
            if let ObjectKind::Slider {
                handle_size: Some(sz),
                ..
            } = kind
                && (!sz.is_finite()
                    || !(crate::MIN_SLIDER_HANDLE_SIZE..=crate::MAX_SLIDER_HANDLE_SIZE)
                        .contains(sz))
            {
                cx.err_at(
                    "kind/handle_size",
                    format!(
                        "slider handle_size must be finite and within {}..={}",
                        crate::MIN_SLIDER_HANDLE_SIZE,
                        crate::MAX_SLIDER_HANDLE_SIZE
                    ),
                );
            }
            if let ObjectKind::Dial {
                start_angle,
                end_angle,
                ..
            } = kind
                && (!start_angle.is_finite()
                    || !end_angle.is_finite()
                    || !(-360.0..=360.0).contains(start_angle)
                    || !(-360.0..=360.0).contains(end_angle)
                    || start_angle >= end_angle)
            {
                cx.err_at(
                    "kind",
                    "dial angles must be finite, within -360..=360, and start_angle must be less than end_angle",
                );
            }
        }
        ObjectKind::ProgressMeter {
            variable, min, max, ..
        } => {
            check_input_variable(course, cx, variable, ValueKind::Number);
            if !min.is_finite() || !max.is_finite() || min >= max {
                cx.err_at(
                    "kind",
                    "progress meter min and max must be finite and min must be less than max",
                );
            }
        }
        ObjectKind::Checkbox { variable, .. } => {
            check_input_variable(course, cx, variable, ValueKind::Bool);
        }
        ObjectKind::RadioGroup { variable, options } => {
            check_input_variable(course, cx, variable, ValueKind::Text);
            if !(crate::MIN_RADIO_OPTIONS..=crate::MAX_RADIO_OPTIONS).contains(&options.len()) {
                cx.err_at(
                    "kind/options",
                    format!(
                        "a radio group needs {} to {} options",
                        crate::MIN_RADIO_OPTIONS,
                        crate::MAX_RADIO_OPTIONS
                    ),
                );
            }
            if cx.should_stop() {
                return;
            }
            let mut values = BTreeSet::new();
            cx.with_field("kind", |cx| {
                cx.with_field("options", |cx| {
                    for (i, option) in options.iter().enumerate() {
                        if option.value.trim().is_empty() {
                            cx.with_index(i, |cx| {
                                cx.err_at("value", "radio option values must not be empty");
                            });
                        } else if !values.insert(option.value.as_str()) {
                            cx.with_index(i, |cx| {
                                cx.err_at(
                                    "value",
                                    format!("duplicate radio option value {:?}", option.value),
                                );
                            });
                        }
                        if cx.should_stop() {
                            return;
                        }
                    }
                });
            });
        }
        _ => {}
    }
}

fn format_secs(ms: u32) -> String {
    if ms.is_multiple_of(1000) {
        format!("{}", ms / 1000)
    } else {
        let s = format!("{:.3}", f64::from(ms) / 1000.0);
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

fn check_timer_object(
    course: &Course,
    cx: &mut Ctx<'_>,
    id: &str,
    duration_ms: u32,
    timeline_ms: u32,
    style: &crate::TextStyle,
) {
    if !(1..=crate::MAX_TIMER_DURATION_MS).contains(&duration_ms) {
        cx.err_at(
            "kind/duration_ms",
            format!(
                "timer duration_ms must be 1..={}",
                crate::MAX_TIMER_DURATION_MS
            ),
        );
    } else if !cx.skip_warnings && duration_ms > timeline_ms {
        cx.warn_at(
            "kind/duration_ms",
            format!(
                "Timer '{id}' runs {} s but its timeline ends at {} s, so it will stop early and never reach its end.",
                format_secs(duration_ms),
                format_secs(timeline_ms),
            ),
        );
    }
    if !style.color.is_valid() {
        cx.err_at(
            "kind/style/color",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", style.color.0),
        );
    }
    if !style.size.is_finite() || style.size <= 0.0 || style.size > crate::MAX_TEXT_SIZE {
        cx.err_at(
            "kind/style/size",
            "timer text size must be finite and within 0..=400",
        );
    }
    check_font_name(course, cx, &style.font, "kind/style/font");
    check_text_style_extras(cx, "kind/style", style);
}

fn check_marker_object(
    course: &Course,
    cx: &mut Ctx<'_>,
    body: &str,
    runs: &[crate::TextRun],
    paragraphs: &[crate::Paragraph],
    color: Option<&crate::Color>,
    label_width: Option<f32>,
) {
    if let Some(width) = label_width
        && (!width.is_finite()
            || !(crate::MIN_MARKER_LABEL_WIDTH..=crate::MAX_MARKER_LABEL_WIDTH).contains(&width))
    {
        cx.err_at(
            "kind/label_width",
            "marker label width must be 80–800 slide pixels",
        );
    }
    if let Some(color) = color
        && !color.is_valid()
    {
        cx.err_at(
            "kind/color",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", color.0),
        );
    }
    if !cx.should_stop() && (!runs.is_empty() || !paragraphs.is_empty()) {
        cx.with_field("kind", |cx| {
            check_text_runs(course, cx, Some(body), runs);
            if !cx.should_stop() {
                check_paragraphs(cx, paragraphs);
            }
        });
    }
}

fn check_scroll_panel_object(cx: &mut Ctx<'_>, content_height: f32, frame_height: f32) {
    if !content_height.is_finite()
        || content_height < 0.0
        || content_height > crate::MAX_SCROLL_CONTENT_HEIGHT
    {
        cx.err_at(
            "kind/content_height",
            format!(
                "scroll panel content_height must be finite and within 0..={}",
                crate::MAX_SCROLL_CONTENT_HEIGHT
            ),
        );
    } else if content_height + 0.5 < frame_height {
        cx.err_at(
            "kind/content_height",
            "scroll panel content_height must be at least the panel's frame height",
        );
    }
}

fn check_web_source(cx: &mut Ctx<'_>, source: &crate::WebSource) {
    match source {
        crate::WebSource::Url { url } => {
            if !crate::is_valid_web_url(url) {
                cx.err_at(
                    "kind/source/url",
                    format!("web URL {url:?} must start with https:// and name a host"),
                );
            }
        }
        crate::WebSource::Folder { path, entry } => {
            if !crate::is_valid_web_folder_path(path) {
                cx.err_at(
                    "kind/source/path",
                    format!(
                        "web folder path {path:?} must be a safe relative path under media/web/"
                    ),
                );
            }
            if !crate::is_valid_web_entry(entry) {
                cx.err_at(
                    "kind/source/entry",
                    format!(
                        "web folder entry {entry:?} must be a safe relative file inside the folder"
                    ),
                );
            }
        }
    }
}

fn check_captions(cx: &mut Ctx<'_>, captions: Option<&str>, object_id: &str) {
    let Some(path) = captions else {
        return;
    };
    if path.trim().is_empty() {
        cx.err_at(
            "kind/captions",
            format!("captions path for object {object_id:?} is empty"),
        );
    } else if !is_safe_relative_path(path) {
        cx.err_at(
            "kind/captions",
            format!(
                "captions path {path:?} for object {object_id:?} must be a safe relative path under media/"
            ),
        );
    } else if !ends_with_ignore_ascii_case(path, ".vtt") {
        cx.err_at(
            "kind/captions",
            format!("captions path {path:?} for object {object_id:?} must end in .vtt"),
        );
    }
}

fn check_media_options(
    cx: &mut Ctx<'_>,
    volume: f32,
    trim: Option<&crate::Trim>,
    fade_in_ms: u64,
    fade_out_ms: u64,
) {
    if !volume.is_finite() || !(0.0..=1.0).contains(&volume) {
        cx.err_at("kind/volume", "volume must be finite and within 0.0..=1.0");
    }
    if fade_in_ms > crate::MAX_TRIM_MS {
        cx.err_at(
            "kind/fade_in_ms",
            format!("fade_in_ms must be at most {} ms", crate::MAX_TRIM_MS),
        );
    }
    if fade_out_ms > crate::MAX_TRIM_MS {
        cx.err_at(
            "kind/fade_out_ms",
            format!("fade_out_ms must be at most {} ms", crate::MAX_TRIM_MS),
        );
    }
    let Some(trim) = trim else {
        return;
    };
    if trim.start_ms > crate::MAX_TRIM_MS {
        cx.err_at(
            "kind/trim/start_ms",
            format!("trim start must be at most {} ms", crate::MAX_TRIM_MS),
        );
    }
    if let Some(end_ms) = trim.end_ms {
        if end_ms > crate::MAX_TRIM_MS {
            cx.err_at(
                "kind/trim/end_ms",
                format!("trim end must be at most {} ms", crate::MAX_TRIM_MS),
            );
        }
        if end_ms <= trim.start_ms {
            cx.err_at("kind/trim/end_ms", "trim end must be after its start");
        }
    }
}

fn check_media_cuts(
    cx: &mut Ctx<'_>,
    trim: Option<&crate::Trim>,
    cuts: &[crate::MediaCut],
    splits: &[u64],
    cues: &[crate::Cue],
) {
    if cuts.len() > crate::MAX_MEDIA_CUTS {
        cx.err_at(
            "kind/cuts",
            format!(
                "at most {} cuts are allowed, found {}",
                crate::MAX_MEDIA_CUTS,
                cuts.len()
            ),
        );
        if cx.should_stop() {
            return;
        }
    }
    if splits.len() > crate::MAX_MEDIA_SPLITS {
        cx.err_at(
            "kind/splits",
            format!(
                "at most {} splits are allowed, found {}",
                crate::MAX_MEDIA_SPLITS,
                splits.len()
            ),
        );
        if cx.should_stop() {
            return;
        }
    }
    for (i, split) in splits.iter().enumerate() {
        if *split > crate::MAX_TRIM_MS {
            cx.err_at(
                &format!("kind/splits/{i}"),
                format!("split point must be at most {} ms", crate::MAX_TRIM_MS),
            );
            if cx.should_stop() {
                return;
            }
        }
    }
    if cuts.is_empty() {
        return;
    }
    for (i, cut) in cuts.iter().enumerate() {
        if cut.start_ms > crate::MAX_TRIM_MS {
            cx.err_at(
                &format!("kind/cuts/{i}/start_ms"),
                format!("cut start must be at most {} ms", crate::MAX_TRIM_MS),
            );
        }
        if cut.end_ms > crate::MAX_TRIM_MS {
            cx.err_at(
                &format!("kind/cuts/{i}/end_ms"),
                format!("cut end must be at most {} ms", crate::MAX_TRIM_MS),
            );
        }
        if cut.end_ms <= cut.start_ms {
            cx.err_at(
                &format!("kind/cuts/{i}/end_ms"),
                format!(
                    "cut [{} ms, {} ms) is empty or reversed; its end must be after its start",
                    cut.start_ms, cut.end_ms
                ),
            );
        } else if cut.end_ms.saturating_sub(cut.start_ms) < crate::MIN_MEDIA_CUT_MS {
            cx.err_at(
                &format!("kind/cuts/{i}/end_ms"),
                format!(
                    "cut [{} ms, {} ms) is shorter than {} ms",
                    cut.start_ms,
                    cut.end_ms,
                    crate::MIN_MEDIA_CUT_MS
                ),
            );
        }
        if cx.should_stop() {
            return;
        }
    }
    // Overlaps are judged on the cuts themselves, sorted, regardless of
    // stored order. Touching cuts ([a, b) and [b, c)) do not overlap.
    let mut sorted: Vec<(usize, crate::MediaCut)> = cuts
        .iter()
        .enumerate()
        .filter(|(_, cut)| cut.end_ms > cut.start_ms)
        .map(|(i, cut)| (i, *cut))
        .collect();
    sorted.sort_by_key(|(_, cut)| (cut.start_ms, cut.end_ms));
    let mut furthest_end: Option<u64> = None;
    for (i, cut) in &sorted {
        if furthest_end.is_some_and(|end| cut.start_ms < end) {
            cx.err_at(
                &format!("kind/cuts/{i}/start_ms"),
                format!(
                    "cut [{} ms, {} ms) overlaps another cut",
                    cut.start_ms, cut.end_ms
                ),
            );
            if cx.should_stop() {
                return;
            }
        }
        furthest_end = Some(furthest_end.map_or(cut.end_ms, |end| end.max(cut.end_ms)));
    }

    let map = crate::ClipMap::new(trim.copied(), cuts, None);

    if let Some(trim) = trim {
        for (i, cut) in cuts.iter().enumerate() {
            let outside =
                cut.end_ms <= trim.start_ms || trim.end_ms.is_some_and(|end| cut.start_ms >= end);
            if outside {
                cx.warn_at(
                    &format!("kind/cuts/{i}"),
                    format!(
                        "cut [{} ms, {} ms) is wholly outside the trim window [{} ms, {}); it removes nothing",
                        cut.start_ms,
                        cut.end_ms,
                        trim.start_ms,
                        trim.end_ms
                            .map_or_else(|| "end of file".to_owned(), |end| format!("{end} ms")),
                    ),
                );
                if cx.should_stop() {
                    return;
                }
            }
        }
    }

    let window_non_empty = map
        .window_end_ms()
        .is_some_and(|end| map.window_start_ms() < end);
    if map.kept_parts().is_empty() && window_non_empty {
        cx.err_at(
            "kind/cuts",
            "cuts remove the whole clip; at least one kept part must remain",
        );
        if cx.should_stop() {
            return;
        }
    }
    for part in map.kept_parts() {
        if let Some(len) = part.len_ms()
            && len < crate::MIN_MEDIA_KEPT_MS
        {
            cx.err_at(
                "kind/cuts",
                format!(
                    "kept part [{} ms, {} ms) is only {len} ms; a kept part must be at least {} ms",
                    part.start_ms,
                    part.end_ms.unwrap_or(u64::MAX),
                    crate::MIN_MEDIA_KEPT_MS
                ),
            );
            if cx.should_stop() {
                return;
            }
        }
    }

    for (i, cue) in cues.iter().enumerate() {
        if map.removed_at_f64(cue.at_ms).is_some() {
            cx.warn_at(
                &format!("kind/cues/{i}/at_ms"),
                format!(
                    "cue {:?} ({:?}) at {} ms is inside a removed part; it will not fire while that part is removed",
                    cue.name, cue.id, cue.at_ms
                ),
            );
            if cx.should_stop() {
                return;
            }
        }
    }
}

fn check_cues(
    cx: &mut Ctx<'_>,
    cues: &[crate::Cue],
    timeline_ms: u32,
    map: &crate::ClipMap,
    legacy_file_time: bool,
) {
    if cues.is_empty() {
        return;
    }
    if cues.len() > crate::MAX_CUES {
        cx.err_at(
            "kind/cues",
            format!("at most {} cues are allowed", crate::MAX_CUES),
        );
        if cx.should_stop() {
            return;
        }
    }
    let mut seen = BTreeSet::new();
    cx.with_field("kind", |cx| {
        cx.with_field("cues", |cx| {
            for (i, cue) in cues.iter().enumerate() {
                cx.with_index(i, |cx| {
                    if !valid_name(&cue.id) {
                        cx.err_at(
                            "id",
                            format!("cue id {:?} must be 1-128 chars of [A-Za-z0-9_-]", cue.id),
                        );
                    } else if !seen.insert(cue.id.as_str()) {
                        cx.err_at("id", format!("duplicate cue id {:?}", cue.id));
                    }
                    if cue.name.trim().is_empty() {
                        cx.err_at("name", "cue name is empty");
                    }
                    if !cue.at_ms.is_finite() || cue.at_ms < 0.0 {
                        cx.err_at("at_ms", "cue at_ms must be finite and at least 0");
                    } else if legacy_file_time {
                        // No trim and no cuts: file time is the only clock,
                        // exactly as before.
                        if cue.at_ms > f64::from(timeline_ms) {
                            cx.err_at(
                                "at_ms",
                                format!(
                                    "cue at {} ms is past the slide or layer timeline duration of {timeline_ms} ms; lengthen the timeline first",
                                    cue.at_ms
                                ),
                            );
                        }
                    } else if map.removed_at_f64(cue.at_ms).is_some() {
                        // Only the removed-part warning (in
                        // `check_media_cuts`) applies; never this error.
                    } else {
                        match map.file_to_clip_f64(cue.at_ms) {
                            Some(clip_ms) if clip_ms > f64::from(timeline_ms) => {
                                cx.err_at(
                                    "at_ms",
                                    format!(
                                        "cue at {clip_ms} ms in the trimmed clip ({} ms in the file) is past the slide or layer timeline duration of {timeline_ms} ms; lengthen the timeline first",
                                        cue.at_ms
                                    ),
                                );
                            }
                            Some(_) => {}
                            None => {
                                cx.warn_at(
                                    "at_ms",
                                    format!(
                                        "cue {:?} ({:?}) at {} ms is outside the trimmed clip; it can never fire",
                                        cue.name, cue.id, cue.at_ms
                                    ),
                                );
                            }
                        }
                    }
                });
                if cx.should_stop() {
                    return;
                }
            }
        });
    });
}

pub(crate) fn frame_dimensions_allowed(f: crate::Rect, kind: &ObjectKind) -> bool {
    match kind {
        // Audio objects are non-visual timeline items and routinely carry 0x0 frames.
        ObjectKind::Audio { .. } => true,
        // Horizontal and vertical line shapes / open paths may have one zero dimension.
        ObjectKind::Shape { shape, .. } if !crate::shape_allows_text(*shape) => {
            f.w > 0.0 || f.h > 0.0
        }
        ObjectKind::Path { path } if !path.closed => f.w > 0.0 || f.h > 0.0,
        _ => f.w > 0.0 && f.h > 0.0,
    }
}

pub(super) fn check_object(
    course: &Course,
    cx: &mut Ctx<'_>,
    o: &Object,
    timeline_ms: u32,
    slide_id: &str,
) {
    if !cx.skip_warnings
        && let Some(repairs) = course
            .editor
            .load_clamps
            .0
            .get(slide_id)
            .and_then(|objects| objects.get(&o.id))
    {
        if let ObjectKind::Slider {
            handle_size: Some(size),
            ..
        } = &o.kind
            && repairs.handle_size == Some(*size)
        {
            cx.warn_at(
                "kind/handle_size",
                "slider handle size was clamped to 8..=96 on load",
            );
        }
        for (i, state) in o.states.iter().enumerate() {
            if let Some(frame) = &state.frame
                && repairs.frames.get(&state.name) == Some(frame)
            {
                cx.with_field_index("states", i, |cx| {
                    cx.warn_at(
                        "frame",
                        "state frame was clamped to the allowed bounds on load",
                    )
                });
            }
        }
    }
    let f = o.frame;
    if ![f.x, f.y, f.w, f.h].iter().all(|v| v.is_finite()) || f.w < 0.0 || f.h < 0.0 {
        cx.err_at("frame", "frame values must be finite and w/h non-negative");
    } else if !coord_ok(f.x) || !coord_ok(f.y) {
        cx.err_at(
            "frame",
            format!(
                "frame x and y must be finite and within ±{} px",
                crate::MAX_OBJECT_FRAME_SIZE
            ),
        );
    } else if f.w > crate::MAX_OBJECT_FRAME_SIZE || f.h > crate::MAX_OBJECT_FRAME_SIZE {
        cx.err_at(
            "frame",
            format!(
                "frame width and height must be at most {} px",
                crate::MAX_OBJECT_FRAME_SIZE
            ),
        );
    } else if !frame_dimensions_allowed(f, &o.kind) {
        cx.err_at("frame", "frame width and height must be greater than 0");
    }
    if !o.rotation.is_finite() || !(0.0..360.0).contains(&o.rotation) {
        cx.err_at(
            "rotation",
            "rotation must be a finite number of degrees in 0..360",
        );
    }
    check_object_effects(cx, o);
    if o.timing.start_ms > crate::MAX_TIMELINE_DURATION_MS {
        cx.err_at(
            "timing/start_ms",
            format!(
                "object start_ms must be at most {}",
                crate::MAX_TIMELINE_DURATION_MS
            ),
        );
    }
    if let Some(end) = o.timing.end_ms {
        if end > crate::MAX_TIMELINE_DURATION_MS {
            cx.err_at(
                "timing/end_ms",
                format!(
                    "object end_ms must be at most {}",
                    crate::MAX_TIMELINE_DURATION_MS
                ),
            );
        } else if end <= o.timing.start_ms {
            cx.err_at("timing", "end_ms must be after start_ms");
        }
    }
    if !cx.skip_warnings && o.timing.start_ms > timeline_ms {
        cx.warn_at(
            "timing",
            "object starts after its timeline ends and will never appear",
        );
    }
    if cx.should_stop() {
        return;
    }
    check_object_kind(course, cx, o, timeline_ms);
    if cx.should_stop() {
        return;
    }
    check_object_states(course, cx, o, slide_id);
    if cx.should_stop() {
        return;
    }
    check_object_animations(cx, o);
    check_animation_windows(cx, o, timeline_ms, slide_id);
    if cx.should_stop() {
        return;
    }
    check_object_motion_paths(cx, o);
}

/// A media path must stay inside the course package. A bad path is a warning,
/// because old files may hold one and still open.
fn check_media_src(cx: &mut Ctx<'_>, src: &str) {
    if !cx.skip_warnings && !src.trim().is_empty() && !is_safe_relative_path(src) {
        cx.warn_at(
            "kind/src",
            format!("media path {src:?} must be a safe relative path inside the course"),
        );
    }
}

/// A spotlight's own fields: its standalone shape, veil colour, opacity and padding.
fn check_spotlight_kind(cx: &mut Ctx<'_>, kind: &ObjectKind) {
    let ObjectKind::Spotlight {
        targets,
        shape,
        veil,
        opacity,
        padding,
        ..
    } = kind
    else {
        return;
    };
    if targets.is_empty() && shape.is_none() {
        cx.err_at(
            "kind/shape",
            "a spotlight without targets needs a shape for its hole",
        );
    }
    if !veil.is_valid() {
        cx.err_at(
            "kind/veil",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", veil.0),
        );
    }
    if !opacity.is_finite() || !(0.0..=1.0).contains(opacity) {
        cx.warn_at(
            "kind/opacity",
            "spotlight opacity must be in 0..=1; it is clamped",
        );
    }
    if !padding.is_finite() || !(0.0..=crate::SPOTLIGHT_MAX_PADDING).contains(padding) {
        cx.warn_at(
            "kind/padding",
            format!(
                "spotlight padding must be in 0..={}; it is clamped",
                crate::SPOTLIGHT_MAX_PADDING
            ),
        );
    }
}

fn check_text_kind(course: &Course, cx: &mut Ctx<'_>, kind: &ObjectKind) {
    let ObjectKind::Text {
        text,
        style,
        runs,
        paragraphs,
        text_style,
        outline,
        fill,
        ..
    } = kind
    else {
        return;
    };
    if text.len() > super::MAX_VALIDATION_TEXT_BYTES {
        cx.err_at(
            "kind/text",
            format!(
                "text must be at most {} bytes",
                super::MAX_VALIDATION_TEXT_BYTES
            ),
        );
    }
    if let Some(outline) = outline {
        cx.with_field("kind", |cx| {
            cx.with_field("outline", |cx| check_outline(cx, outline));
        });
    }
    cx.with_field("kind", |cx| {
        check_insets(cx, style.insets.as_ref());
        check_text_style_extras(cx, "style", style);
    });
    if !cx.skip_warnings
        && let Some(id) = text_style
        && !course.text_styles.iter().any(|named| &named.id == id)
        && !crate::is_builtin_text_style(id)
    {
        cx.warn_at(
            "kind/text_style",
            format!("text style {id:?} does not exist; the box keeps its own look"),
        );
    }
    if let Some(fill) = fill
        && !fill.is_valid()
    {
        cx.err_at(
            "kind/fill",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", fill.0),
        );
    }
    if !style.color.is_valid() {
        cx.err_at(
            "kind/style/color",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", style.color.0),
        );
    }
    check_font_size(cx, "kind/style/size", style.size);
    check_font_name(course, cx, &style.font, "kind/style/font");
    if !cx.should_stop() && (!runs.is_empty() || !paragraphs.is_empty()) {
        cx.with_field("kind", |cx| {
            check_text_runs(course, cx, Some(text), runs);
            if !cx.should_stop() {
                check_paragraphs(cx, paragraphs);
            }
        });
    }
}

fn check_object_kind(course: &Course, cx: &mut Ctx<'_>, o: &Object, timeline_ms: u32) {
    match &o.kind {
        ObjectKind::Text { .. } => check_text_kind(course, cx, &o.kind),
        ObjectKind::Shape {
            shape,
            fill,
            fill_style,
            outline,
            text,
            adjust: _,
            reflection,
            soft_edge,
            effect_3d,
        } => {
            if !fill.is_valid() {
                cx.err_at(
                    "kind/fill",
                    format!("color {:?} is not #RRGGBB or #RRGGBBAA", fill.0),
                );
                if cx.should_stop() {
                    return;
                }
            }
            check_picture_effects(cx, reflection.as_ref(), *soft_edge);
            check_effect_3d(cx, effect_3d.as_ref());
            if let Some(fill_style) = fill_style {
                check_fill_style(cx, fill_style);
            }
            if !cx.should_stop() {
                check_shape_outline_and_text(course, cx, *shape, outline.as_ref(), text.as_ref());
            }
        }
        ObjectKind::Image {
            src,
            crop,
            outline,
            adjust,
            reflection,
            soft_edge,
            effect_3d,
            frame,
            ..
        } => {
            check_effect_3d(cx, effect_3d.as_ref());
            if let Some(frame) = frame {
                cx.with_field("kind", |cx| {
                    cx.with_field("frame", |cx| check_picture_frame(cx, frame));
                });
            }
            if let Some(outline) = outline {
                cx.with_field("kind", |cx| {
                    cx.with_field("outline", |cx| check_outline(cx, outline));
                });
            }
            check_picture_effects(cx, reflection.as_ref(), *soft_edge);
            if let Some(adjust) = adjust {
                cx.with_field("kind", |cx| {
                    cx.with_field("adjust", |cx| check_picture_adjust(cx, adjust));
                });
            }
            if let Some(crop) = crop
                && let Some(message) = check_crop_values(*crop)
            {
                cx.err_at("kind/crop", message);
            }
            // A picture placeholder's empty src is the point: the slide that
            // fills it supplies the picture.
            if src.trim().is_empty() && o.placeholder.is_none() {
                cx.err_at("kind/src", "media src is empty");
            }
            check_media_src(cx, src);
        }
        ObjectKind::Video {
            src,
            poster,
            cues,
            captions,
            volume,
            trim,
            cuts,
            splits,
            fade_in_ms,
            fade_out_ms,
            ..
        } => {
            // A media placeholder's empty src is the point: the slide that
            // fills it supplies the video.
            if src.trim().is_empty() && o.placeholder.is_none() {
                cx.err_at("kind/src", "media src is empty");
            }
            check_media_src(cx, src);
            if let Some(poster) = poster
                && !crate::is_image_src(poster)
            {
                cx.err_at(
                    "kind/poster",
                    format!("video poster {poster:?} must be a safe relative path to an image"),
                );
            }
            if !cx.should_stop() {
                let legacy_file_time = trim.is_none() && cuts.is_empty();
                let map = crate::ClipMap::new(*trim, cuts, None);
                check_cues(cx, cues, timeline_ms, &map, legacy_file_time);
            }
            if !cx.should_stop() {
                check_captions(cx, captions.as_deref(), &o.id);
            }
            if !cx.should_stop() {
                check_media_options(cx, *volume, trim.as_ref(), *fade_in_ms, *fade_out_ms);
            }
            if !cx.should_stop() {
                check_media_cuts(cx, trim.as_ref(), cuts, splits, cues);
            }
        }
        ObjectKind::Lottie { src, speed, .. } => {
            if src.trim().is_empty() && o.placeholder.is_none() {
                cx.err_at("kind/src", "media src is empty");
            }
            check_media_src(cx, src);
            if !speed.is_finite()
                || !(crate::LOTTIE_MIN_SPEED..=crate::LOTTIE_MAX_SPEED).contains(speed)
            {
                cx.err_at(
                    "kind/speed",
                    "Lottie speed must be finite and within 0.1..=4",
                );
            }
        }
        ObjectKind::Web { source, .. } => check_web_source(cx, source),
        ObjectKind::TextEntry { .. }
        | ObjectKind::Slider { .. }
        | ObjectKind::Dial { .. }
        | ObjectKind::Checkbox { .. }
        | ObjectKind::RadioGroup { .. }
        | ObjectKind::ProgressMeter { .. } => check_input_object(course, cx, &o.kind),
        ObjectKind::Timer {
            duration_ms, style, ..
        } => check_timer_object(course, cx, &o.id, *duration_ms, timeline_ms, style),
        ObjectKind::Marker {
            body,
            runs,
            paragraphs,
            color,
            label_width,
            ..
        } => check_marker_object(
            course,
            cx,
            body,
            runs,
            paragraphs,
            color.as_ref(),
            *label_width,
        ),
        ObjectKind::ScrollPanel { content_height, .. } => {
            check_scroll_panel_object(cx, *content_height, o.frame.h)
        }
        ObjectKind::Icon {
            name,
            path,
            fill,
            outline,
            background,
            ..
        } => {
            cx.with_field("kind", |cx| {
                check_icon(cx, name, path, fill, outline.as_ref(), background.as_ref());
            });
        }
        ObjectKind::Path { path } => {
            check_path(course, cx, path);
        }
        ObjectKind::Table {
            columns,
            rows,
            borders,
            style,
            ..
        } => {
            check_table(course, cx, columns, rows, borders);
            if let Some(style) = style
                && !style.color.is_valid()
            {
                cx.err_at(
                    "kind/style/color",
                    format!("color {:?} is not #RRGGBB or #RRGGBBAA", style.color.0),
                );
            }
        }
        ObjectKind::Spotlight { .. } => check_spotlight_kind(cx, &o.kind),
        ObjectKind::Hotspot { shape, points, .. } => {
            cx.with_field("kind", |cx| match shape {
                crate::HotspotObjectShape::Freeform => {
                    if points.len() < 3 || points.len() > crate::PATH_MAX_POINTS {
                        cx.err_at(
                            "points",
                            format!(
                                "a freeform hotspot needs 3..={} points",
                                crate::PATH_MAX_POINTS
                            ),
                        );
                    } else if let Some((i, _)) =
                        points.iter().enumerate().find(|(_, p)| !p.is_valid())
                    {
                        cx.with_field("points", |cx| {
                            cx.with_index(i, |cx| {
                                cx.err("hotspot points must be finite fractions within 0..=1");
                            });
                        });
                    }
                }
                crate::HotspotObjectShape::Rect | crate::HotspotObjectShape::Oval => {
                    if !points.is_empty() {
                        cx.err_at("points", "only freeform hotspots may have points");
                    }
                }
            });
        }
        ObjectKind::Button {
            label,
            fill,
            fill_style,
            style,
            icon,
            outline,
            reflection,
            soft_edge,
            effect_3d,
        } => {
            check_picture_effects(cx, reflection.as_ref(), *soft_edge);
            check_effect_3d(cx, effect_3d.as_ref());
            check_button_outline(cx, outline.as_ref());
            check_button_kind(course, cx, fill, fill_style.as_ref(), style.as_ref());
            check_button_icon(cx, &o.id, label, icon.as_ref());
        }
        ObjectKind::Audio {
            src,
            captions,
            volume,
            trim,
            cuts,
            splits,
            fade_in_ms,
            fade_out_ms,
            ..
        } => {
            if src.trim().is_empty() && o.placeholder.is_none() {
                cx.err_at("kind/src", "media src is empty");
            }
            check_media_src(cx, src);
            if !cx.should_stop() {
                check_captions(cx, captions.as_deref(), &o.id);
            }
            if !cx.should_stop() {
                check_media_options(cx, *volume, trim.as_ref(), *fade_in_ms, *fade_out_ms);
            }
            if !cx.should_stop() {
                check_media_cuts(cx, trim.as_ref(), cuts, splits, &[]);
            }
        }
    }
}

fn check_button_outline(cx: &mut Ctx<'_>, outline: Option<&crate::Outline>) {
    if let Some(outline) = outline {
        cx.with_field("kind", |cx| {
            cx.with_field("outline", |cx| check_outline(cx, outline));
        });
    }
}

fn check_button_icon(cx: &mut Ctx<'_>, id: &str, label: &str, icon: Option<&crate::ButtonIcon>) {
    let Some(icon) = icon else { return };
    cx.with_field("kind", |cx| {
        cx.with_field("icon", |cx| {
            let ink = icon
                .color
                .clone()
                .unwrap_or_else(|| crate::Color("#000000".to_owned()));
            check_icon(cx, &icon.name, &icon.path, &ink, None, None);
        });
    });
    if icon.position == crate::ButtonIconPosition::Only && label.trim().is_empty() {
        cx.warn(format!(
            "Button {id:?} shows only an icon and has no label. The label is its name for screen readers and keyboard users; give it one."
        ));
    }
}

fn check_button_kind(
    course: &Course,
    cx: &mut Ctx<'_>,
    fill: &crate::Color,
    fill_style: Option<&crate::FillStyle>,
    style: Option<&crate::TextStyle>,
) {
    if !fill.is_valid() {
        cx.err_at(
            "kind/fill",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", fill.0),
        );
    }
    if let Some(fill_style) = fill_style {
        check_fill_style(cx, fill_style);
    }
    if let Some(style) = style {
        if !style.color.is_valid() {
            cx.err_at(
                "kind/style/color",
                format!("color {:?} is not #RRGGBB or #RRGGBBAA", style.color.0),
            );
        }
        if !style.size.is_finite() || style.size <= 0.0 || style.size > crate::MAX_TEXT_SIZE {
            cx.err_at(
                "kind/style/size",
                "button text size must be finite and within 0..=400",
            );
        }
        check_font_name(course, cx, &style.font, "kind/style/font");
        cx.with_field("kind", |cx| {
            check_insets(cx, style.insets.as_ref());
            check_text_style_extras(cx, "style", style);
        });
    }
}

/// Hard cap on state names in validation: values longer than
/// [`crate::MAX_STATE_NAME_CHARS`] warn for legacy compatibility, while
/// hostile multi-kilobyte strings are rejected as errors.
const MAX_STATE_NAME_HARD_CHARS: usize = 1024;

/// Truncate a string for inclusion in validation diagnostics so hostile
/// multi-kilobyte values are never echoed in full.
fn truncate_for_issue(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}\u{2026}")
    } else {
        prefix
    }
}

/// Whether any enabled trigger on `slide_id` (its base slide, its layers, or
/// its master) sets `object` (or an interactive group containing `object`) to
/// `state`. A state an author drives on purpose with `change_state` is not a
/// misspelling.
fn state_set_by_trigger(course: &Course, slide_id: &str, object: &str, state: &str) -> bool {
    let Some(slide) = course.slide(slide_id) else {
        return false;
    };
    let group_id = slide
        .interactive_group_of_object(object)
        .map(|(g, _)| g.id.as_str());
    slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| layer.triggers.iter()))
        .chain(
            slide
                .master
                .as_deref()
                .and_then(|mid| course.master(mid))
                .into_iter()
                .flat_map(|master| master.triggers.iter()),
        )
        .any(|t| {
            !t.disabled
                && matches!(
                    &t.action,
                    Action::ChangeState { object: o, state: st }
                        if (o == object || Some(o.as_str()) == group_id) && st == state
                )
        })
}

fn check_state_spelling(
    cx: &mut Ctx<'_>,
    course: &Course,
    slide_id: &str,
    object: &str,
    name: &str,
) {
    if crate::is_auto_builtin_state(name)
        || name.eq_ignore_ascii_case("normal")
        || name.eq_ignore_ascii_case("hidden")
    {
        return;
    }
    // Ignore spacing, format controls and variation selectors only for this
    // diagnostic. Stored names and trigger comparisons remain exact.
    let invisible = |c: &char| {
        c.is_whitespace()
            || c.is_control()
            || matches!(
                c,
                '\u{ad}'
                    | '\u{34f}'
                    | '\u{61c}'
                    | '\u{115f}'
                    | '\u{1160}'
                    | '\u{17b4}'..='\u{17b5}'
                    | '\u{180b}'..='\u{180f}'
                    | '\u{200b}'..='\u{200f}'
                    | '\u{202a}'..='\u{202e}'
                    | '\u{2060}'..='\u{206f}'
                    | '\u{3164}'
                    | '\u{fe00}'..='\u{fe0f}'
                    | '\u{feff}'
                    | '\u{ffa0}'
                    | '\u{e0000}'..='\u{e0fff}'
            )
    };
    let compact: String = name
        .chars()
        .filter(|c| !invisible(c))
        .take(crate::MAX_STATE_NAME_CHARS + 1)
        .collect();
    if name.chars().any(char::is_control) {
        cx.warn_at("name", "state name contains a control character");
        return;
    }
    if compact.is_empty() && !name.trim().is_empty() {
        cx.warn_at("name", "state name contains only invisible characters");
        return;
    }
    if state_set_by_trigger(course, slide_id, object, name) {
        return;
    }
    if let Some(builtin) = crate::AUTO_BUILTIN_STATES
        .iter()
        .find(|b| compact.eq_ignore_ascii_case(b))
    {
        cx.warn_at(
            "name",
            format!("use the exact spelling `{builtin}` for this state to react automatically"),
        );
    } else if let Some(builtin) = ["normal", "hidden"]
        .into_iter()
        .find(|b| compact.eq_ignore_ascii_case(b))
    {
        cx.warn_at(
            "name",
            format!(
                "state name looks like built-in state `{builtin}` but will not be treated as it"
            ),
        );
    }
}

fn check_object_states(course: &Course, cx: &mut Ctx<'_>, o: &Object, slide_id: &str) {
    if !cx.skip_warnings && o.states.len() > crate::MAX_STATES_PER_OBJECT {
        cx.warn_at(
            "states",
            format!(
                "object has {} states; at most {} are recommended",
                o.states.len(),
                crate::MAX_STATES_PER_OBJECT
            ),
        );
    }
    if !o.states.is_empty() {
        let mut seen = BTreeSet::new();
        cx.with_field("states", |cx| {
            for (i, s) in o.states.iter().enumerate() {
                cx.with_index(i, |cx| {
                    let preview = truncate_for_issue(&s.name, crate::MAX_STATE_NAME_CHARS);
                    if !cx.skip_warnings && s.name.trim() != s.name && !s.name.trim().is_empty() {
                        cx.warn(format!(
                            "state name {preview:?} has leading or trailing space; names are compared exactly, so trigger targets will miss it. Rename the state.",
                        ));
                    }
                    if !cx.skip_warnings {
                        check_state_spelling(cx, course, slide_id, &o.id, &s.name);
                    }
                    let char_count = s.name.chars().count();
                    if s.name.eq_ignore_ascii_case("normal") {
                        cx.err("`normal` is the object's own appearance; don't redefine it");
                    } else if s.name.trim().is_empty() {
                        cx.err("state name is empty");
                    } else if char_count > MAX_STATE_NAME_HARD_CHARS {
                        cx.err(format!(
                            "state name {preview:?} is longer than {MAX_STATE_NAME_HARD_CHARS} characters",
                        ));
                    } else if !cx.skip_warnings {
                        if s.name.eq_ignore_ascii_case("hidden") {
                            cx.warn("`hidden` is built in and needs no state definition");
                        } else if char_count > crate::MAX_STATE_NAME_CHARS {
                            cx.warn(format!(
                                "state name {preview:?} is longer than {} characters",
                                crate::MAX_STATE_NAME_CHARS
                            ));
                        }
                    }
                    if !seen.insert(s.name.as_str()) {
                        cx.err(format!("duplicate state {preview:?}"));
                    }
                    if let Some(c) = &s.fill
                        && !c.is_valid()
                    {
                        cx.err_at(
                            "fill",
                            format!("color {:?} is not #RRGGBB or #RRGGBBAA", c.0),
                        );
                    }
                    if !cx.skip_warnings
                        && let Some(src) = &s.src
                    {
                        let obj_label = if o.name.trim().is_empty() {
                            o.id.as_str()
                        } else {
                            o.name.as_str()
                        };
                        if src.trim().is_empty() {
                            cx.warn_at(
                                "src",
                                format!(
                                    "State \u{201C}{}\u{201D} on \u{201C}{obj_label}\u{201D} has an empty image path; the base image will be used.",
                                    s.name
                                ),
                            );
                        } else {
                            if !matches!(
                                o.kind,
                                ObjectKind::Image { .. }
                                    | ObjectKind::Video { .. }
                                    | ObjectKind::Audio { .. }
                                    | ObjectKind::Lottie { .. }
                            ) {
                                cx.warn_at(
                                    "src",
                                    format!(
                                        "State \u{201C}{}\u{201D} on \u{201C}{obj_label}\u{201D} sets a file, which only applies to image, video, audio and Lottie objects.",
                                        s.name
                                    ),
                                );
                            }
                            if !is_safe_relative_path(src) {
                                cx.warn_at(
                                    "src",
                                    format!(
                                        "State \u{201C}{}\u{201D} on \u{201C}{obj_label}\u{201D} points at a file outside the course. Choose the image again from the state card.",
                                        s.name
                                    ),
                                );
                            }
                        }
                    }
                    if !cx.should_stop() {
                        check_state_widened_overrides(course, cx, s);
                    }
                    if !cx.should_stop() {
                        check_state_extras(course, cx, &s.extras);
                    }
                });
                if cx.should_stop() {
                    return;
                }
            }
        });
    }
    if !cx.should_stop() && !o.has_state(&o.initial_state) {
        cx.err_at(
            "initial_state",
            format!("state {:?} is not defined on this object", o.initial_state),
        );
    }
}

fn check_state_widened_overrides(course: &Course, cx: &mut Ctx<'_>, s: &crate::StateDef) {
    for (field, is_set, is_clear) in [
        ("fill_style", s.fill_style.is_some(), s.clear_fill_style),
        ("outline", s.outline.is_some(), s.clear_outline),
        ("shadow", s.shadow.is_some(), s.clear_shadow),
        ("glow", s.glow.is_some(), s.clear_glow),
        ("crop", s.crop.is_some(), s.clear_crop),
        ("image_shape", s.image_shape.is_some(), s.clear_image_shape),
    ] {
        if is_set && is_clear {
            cx.err_at(
                field,
                format!("state cannot both set {field} and clear_{field}"),
            );
            if cx.should_stop() {
                return;
            }
        }
    }
    if let Some(fill_style) = &s.fill_style {
        check_fill_style(cx, fill_style);
        if cx.should_stop() {
            return;
        }
    }
    if let Some(outline) = &s.outline {
        cx.with_field("outline", |cx| check_outline(cx, outline));
        if cx.should_stop() {
            return;
        }
    }
    if let Some(t) = &s.text
        && t.len() > super::MAX_VALIDATION_TEXT_BYTES
    {
        cx.err_at(
            "text",
            format!(
                "text must be at most {} bytes",
                super::MAX_VALIDATION_TEXT_BYTES
            ),
        );
        if cx.should_stop() {
            return;
        }
    }
    if let Some(ts) = &s.text_style {
        if !ts.color.is_valid() {
            cx.err_at(
                "text_style/color",
                format!("color {:?} is not #RRGGBB or #RRGGBBAA", ts.color.0),
            );
        }
        check_font_size(cx, "text_style/size", ts.size);
        check_font_name(course, cx, &ts.font, "text_style/font");
        check_insets_at(cx, "text_style/insets", ts.insets.as_ref());
        check_text_style_extras(cx, "text_style", ts);
        if cx.should_stop() {
            return;
        }
    }
    if let Some(runs) = &s.runs {
        check_text_runs(course, cx, s.text.as_deref(), runs);
        if cx.should_stop() {
            return;
        }
    }
    if let Some(paragraphs) = &s.paragraphs {
        check_paragraphs(cx, paragraphs);
        if cx.should_stop() {
            return;
        }
    }
    if let Some(opacity) = s.opacity
        && (!opacity.is_finite() || !(0.0..=1.0).contains(&opacity))
    {
        cx.err_at("opacity", "opacity must be a finite number in 0..=1");
    }
    if let Some(shadow) = &s.shadow {
        cx.with_field("shadow", |cx| check_shadow(cx, shadow));
    }
    if let Some(glow) = &s.glow {
        cx.with_field("glow", |cx| check_glow(cx, glow));
    }
    if let Some(crop) = s.crop
        && let Some(msg) = check_crop_values(crop)
    {
        cx.err_at("crop", msg);
    }
    if let Some(rotation) = s.rotation
        && (!rotation.is_finite() || !(0.0..360.0).contains(&rotation))
    {
        cx.err_at(
            "rotation",
            "rotation must be a finite number of degrees in 0..360",
        );
    }
    if let Some(scale) = s.scale
        && (!scale.is_finite()
            || !(crate::MIN_STATE_SCALE..=crate::MAX_STATE_SCALE).contains(&scale))
    {
        cx.err_at(
            "scale",
            "scale must be a finite number in 0.1..=5 (1 = unchanged)",
        );
    }
    if let Some(f) = s.frame {
        let size_range = crate::MIN_STATE_FRAME_SIZE..=crate::MAX_OBJECT_FRAME_SIZE;
        if !coord_ok(f.x)
            || !coord_ok(f.y)
            || !f.w.is_finite()
            || !f.h.is_finite()
            || !size_range.contains(&f.w)
            || !size_range.contains(&f.h)
        {
            cx.err_at(
                "frame",
                "state frame must be finite, x and y within ±100000, w and h in 1..=100000",
            );
        }
    }
}

fn check_state_extra_kind(course: &Course, cx: &mut Ctx<'_>, kind: &crate::StateExtraKind) {
    match kind {
        crate::StateExtraKind::Shape {
            shape,
            fill,
            fill_style,
            outline,
            text,
            adjust: _,
        } => {
            if !fill.is_valid() {
                cx.err_at(
                    "kind/fill",
                    format!("color {:?} is not #RRGGBB or #RRGGBBAA", fill.0),
                );
            }
            if !cx.should_stop()
                && let Some(fs) = fill_style
            {
                check_fill_style(cx, fs);
            }
            if !cx.should_stop() {
                check_shape_outline_and_text(course, cx, *shape, outline.as_ref(), text.as_ref());
            }
        }
        crate::StateExtraKind::Image {
            src,
            alt: _,
            crop,
            outline,
            shape: _,
        } => {
            if src.trim().is_empty() {
                cx.err_at("kind/src", "media src is empty");
            } else if !is_safe_relative_path(src) {
                cx.err_at(
                    "kind/src",
                    format!("media src {src:?} must be a safe relative path"),
                );
            }
            if let Some(crop) = crop
                && let Some(message) = check_crop_values(*crop)
            {
                cx.err_at("kind/crop", message);
            }
            if !cx.should_stop()
                && let Some(outline) = outline
            {
                cx.with_field("kind", |cx| {
                    cx.with_field("outline", |cx| check_outline(cx, outline));
                });
            }
        }
        crate::StateExtraKind::Text {
            text,
            style,
            runs,
            paragraphs,
            autofit: _,
            outline,
            point_text: _,
        } => {
            if text.len() > super::MAX_VALIDATION_TEXT_BYTES {
                cx.err_at(
                    "kind/text",
                    format!(
                        "text must be at most {} bytes",
                        super::MAX_VALIDATION_TEXT_BYTES
                    ),
                );
            }
            if !style.color.is_valid() {
                cx.err_at(
                    "kind/style/color",
                    format!("color {:?} is not #RRGGBB or #RRGGBBAA", style.color.0),
                );
            }
            check_font_size(cx, "kind/style/size", style.size);
            check_font_name(course, cx, &style.font, "kind/style/font");
            cx.with_field("kind", |cx| {
                check_insets(cx, style.insets.as_ref());
                check_text_style_extras(cx, "style", style);
            });
            if !cx.should_stop()
                && (!runs.is_empty() || !paragraphs.is_empty() || outline.is_some())
            {
                cx.with_field("kind", |cx| {
                    check_text_runs(course, cx, Some(text), runs);
                    if !cx.should_stop() {
                        check_paragraphs(cx, paragraphs);
                    }
                    if !cx.should_stop()
                        && let Some(outline) = outline
                    {
                        cx.with_field("outline", |cx| check_outline(cx, outline));
                    }
                });
            }
        }
        crate::StateExtraKind::Path { path } => {
            check_path(course, cx, path);
            if path.connector.is_some() {
                cx.err_at(
                    "kind/path/connector",
                    "state extra paths cannot be connectors",
                );
            }
            if path.start_glue.is_some() || path.end_glue.is_some() {
                cx.err_at(
                    "kind/path/glue",
                    "state extra paths cannot have connector glue",
                );
            }
        }
    }
}

fn check_state_extras(course: &Course, cx: &mut Ctx<'_>, extras: &[crate::StateExtra]) {
    if extras.is_empty() {
        return;
    }
    if extras.len() > crate::MAX_STATE_EXTRAS {
        cx.err_at(
            "extras",
            format!(
                "a state may have at most {} extras (found {})",
                crate::MAX_STATE_EXTRAS,
                extras.len()
            ),
        );
        if cx.should_stop() {
            return;
        }
    }
    let mut seen_ids = BTreeSet::new();
    cx.with_field("extras", |cx| {
        for (ei, extra) in extras.iter().enumerate() {
            cx.with_index(ei, |cx| {
                if !valid_name(&extra.id) {
                    cx.err_at(
                        "id",
                        format!(
                            "extra id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                            extra.id
                        ),
                    );
                }
                if !seen_ids.insert(extra.id.as_str()) {
                    cx.err_at("id", format!("duplicate extra id {:?}", extra.id));
                }
                if !coord_ok(extra.frame.x)
                    || !coord_ok(extra.frame.y)
                    || !extent_ok(extra.frame.w)
                    || !extent_ok(extra.frame.h)
                {
                    cx.err_at(
                        "frame",
                        "extra frame coordinates must be finite, x and y within ±100000, and w and h greater than 0 and at most 100000",
                    );
                }
                if !extra.opacity.is_finite() || !(0.0..=1.0).contains(&extra.opacity) {
                    cx.err_at("opacity", "opacity must be a finite number in 0..=1");
                }
                if !extra.rotation.is_finite() || !(0.0..360.0).contains(&extra.rotation) {
                    cx.err_at(
                        "rotation",
                        "rotation must be a finite number of degrees in 0..360",
                    );
                }
                if let Some(shadow) = &extra.shadow {
                    cx.with_field("shadow", |cx| check_shadow(cx, shadow));
                }
                if let Some(glow) = &extra.glow {
                    cx.with_field("glow", |cx| check_glow(cx, glow));
                }
                if !cx.should_stop() {
                    check_state_extra_kind(course, cx, &extra.kind);
                }
            });
            if cx.should_stop() {
                return;
            }
        }
    });
}

pub(super) fn check_animations(
    cx: &mut Ctx<'_>,
    entrance: Option<&crate::Animation>,
    exit: Option<&crate::Animation>,
    emphasis: &[crate::Emphasis],
    subject: &str,
    allows_paragraph_starts: bool,
) {
    for (which, anim) in [("entrance", entrance), ("exit", exit)] {
        if let Some(anim) = anim {
            check_anim_effect(cx, which, &anim.effect);
            check_paragraph_starts(
                cx,
                which,
                anim,
                which == "entrance" && allows_paragraph_starts,
            );
            if anim.duration_ms == 0 || anim.duration_ms > 60000 {
                cx.err_at(
                    &format!("{which}/duration_ms"),
                    "animation duration_ms must be 1..=60000",
                );
            }
        }
    }
    if emphasis.len() > crate::MAX_EMPHASIS_PER_OBJECT {
        cx.err_at(
            "emphasis",
            format!(
                "{subject} has at most {} emphasis animations",
                crate::MAX_EMPHASIS_PER_OBJECT
            ),
        );
    }
    for (i, e) in emphasis.iter().enumerate() {
        if e.effect.def().is_none() {
            cx.warn_at(
                &format!("emphasis/{i}/effect/type"),
                format!(
                    "unknown emphasis effect `{}`; it plays as `{}`",
                    e.effect.id,
                    crate::FALLBACK_EMPHASIS
                ),
            );
        }
        if e.duration_ms == 0 || e.duration_ms > 60000 {
            cx.err_at(
                &format!("emphasis/{i}/duration_ms"),
                "emphasis duration_ms must be 1..=60000",
            );
        }
        if e.repeat == 0 || e.repeat > crate::MAX_EMPHASIS_REPEAT {
            cx.err_at(
                &format!("emphasis/{i}/repeat"),
                format!("emphasis repeat must be 1..={}", crate::MAX_EMPHASIS_REPEAT),
            );
        }
    }
}

fn check_paragraph_starts(cx: &mut Ctx<'_>, which: &str, anim: &crate::Animation, allowed: bool) {
    let Some(starts) = &anim.paragraph_starts_ms else {
        return;
    };
    let field = format!("{which}/paragraph_starts_ms");
    if !allowed || anim.sequence != crate::Sequence::ByParagraph {
        cx.err_at(
            &field,
            "paragraph starts require a by-paragraph object entrance",
        );
    }
    if starts.len() > crate::MAX_PARAGRAPH_STARTS {
        cx.err_at(&field, "at most 2000 paragraph starts are allowed");
    } else if !starts.is_sorted() {
        cx.warn_at(
            &field,
            "paragraph starts decrease and will be sorted for playback",
        );
    }
}

fn check_object_animations(cx: &mut Ctx<'_>, o: &Object) {
    // A spotlight's entrance and exit are checked against its own registry; only the emphasis
    // checks of the generic path apply to it.
    let spotlight = matches!(o.kind, ObjectKind::Spotlight { .. });
    if spotlight {
        check_spotlight_animations(cx, o);
    }
    check_animations(
        cx,
        o.entrance.as_ref().filter(|_| !spotlight),
        o.exit.as_ref().filter(|_| !spotlight),
        &o.emphasis,
        "an object",
        !spotlight,
    );
}

/// A spotlight plays only the effects in the spotlight registry, always as one object.
fn check_spotlight_animations(cx: &mut Ctx<'_>, o: &Object) {
    for (which, anim) in [("entrance", &o.entrance), ("exit", &o.exit)] {
        let Some(anim) = anim else { continue };
        check_paragraph_starts(cx, which, anim, false);
        if crate::spotlight_effect_def(&anim.effect.id).is_none() {
            cx.err_at(
                &format!("{which}/effect/type"),
                format!(
                    "a spotlight cannot use the effect `{}`; use appear, fade, grow or shrink",
                    anim.effect.id
                ),
            );
        }
        if anim.duration_ms == 0 || anim.duration_ms > 60000 {
            cx.err_at(
                &format!("{which}/duration_ms"),
                "animation duration_ms must be 1..=60000",
            );
        }
        let bare = crate::AnimEffect {
            id: anim.effect.id.clone(),
            ..crate::AnimEffect::default()
        };
        if anim.effect != bare {
            cx.err_at(
                &format!("{which}/effect"),
                "a spotlight effect takes no options (no direction, shape, spokes, orientation, distance or turn)",
            );
        }
        if !anim.sequence.is_as_one() {
            cx.err_at(
                &format!("{which}/sequence"),
                "a spotlight plays as one object; sequence must be as_one",
            );
        }
    }
}

/// Warn about animations that the object's or group's time window or the timeline cuts off. The
/// window runs from `timing.start_ms` to `timing.end_ms`, or to the timeline's end. An entrance
/// plays from the start, an exit over `[end - duration, end)`, an emphasis over its own span and
/// only while visible.
pub(super) fn check_anim_windows(
    cx: &mut Ctx<'_>,
    who: &str,
    timing: &crate::Timing,
    entrance: Option<&crate::Animation>,
    exit: Option<&crate::Animation>,
    emphasis: &[crate::Emphasis],
    timeline_ms: u32,
) {
    if cx.skip_warnings {
        return;
    }
    let start = timing.start_ms;
    let end = timing.end_ms.map_or(timeline_ms, |e| e.min(timeline_ms));
    if start >= end {
        return;
    }
    if let Some(a) = entrance
        && start.saturating_add(a.duration_ms) > end
    {
        cx.warn_at(
            "entrance",
            format!(
                "{who}: the {} ms entrance animation does not finish before the window ends at {end} ms",
                a.duration_ms
            ),
        );
    }
    if let Some(a) = exit
        && end.saturating_sub(a.duration_ms) < start
    {
        cx.warn_at(
            "exit",
            format!(
                "{who}: the {} ms exit animation does not fit in the window of {start} to {end} ms",
                a.duration_ms
            ),
        );
    }
    for (i, e) in emphasis.iter().enumerate() {
        if e.start_ms < start || e.end_ms() > end {
            cx.warn_at(
                &format!("emphasis/{i}"),
                format!(
                    "{who}: emphasis {i} plays from {} to {} ms, outside the window of {start} to {end} ms",
                    e.start_ms,
                    e.end_ms()
                ),
            );
        }
    }
}

fn check_animation_windows(cx: &mut Ctx<'_>, o: &Object, timeline_ms: u32, slide_id: &str) {
    let who = if slide_id.is_empty() {
        format!("object {:?}", o.id)
    } else {
        format!("object {:?} on slide {slide_id:?}", o.id)
    };
    check_anim_windows(
        cx,
        &who,
        &o.timing,
        o.entrance.as_ref(),
        o.exit.as_ref(),
        &o.emphasis,
        timeline_ms,
    );
}

/// Unknown effect ids and options the effect does not take are warnings: the file still
/// plays (an unknown effect as a fade, an extra option ignored).
fn check_anim_effect(cx: &mut Ctx<'_>, which: &str, effect: &crate::AnimEffect) {
    let Some(def) = effect.def() else {
        cx.warn_at(
            &format!("{which}/effect/type"),
            format!(
                "unknown animation effect `{}`; it plays as `{}`",
                effect.id,
                crate::FALLBACK_EFFECT
            ),
        );
        return;
    };
    for (field, message) in def.option_problems(effect) {
        cx.warn_at(
            &format!("{which}/effect/{field}"),
            format!("{message}; it plays with the default"),
        );
    }
}

/// The same rule package paths use: no absolute paths, drive letters, URL
/// schemes, backslashes, control characters, or `.`/`..` segments.
pub(super) fn is_safe_relative_path(path: &str) -> bool {
    if path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains(':')
        || path.contains('"')
    {
        return false;
    }
    if path.chars().any(char::is_control) {
        return false;
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return false;
        }
    }
    true
}

/// Every control point finite and within ±100 000, as the anchors.
fn check_motion_controls(cx: &mut Ctx<'_>, controls: &[Option<[crate::Point; 2]>]) {
    let in_range = |v: f32| v.is_finite() && (-100_000.0..=100_000.0).contains(&v);
    cx.with_field("controls", |cx| {
        for (ci, pair) in controls.iter().enumerate() {
            let Some(pair) = pair else { continue };
            if pair.iter().any(|p| !in_range(p.x) || !in_range(p.y)) {
                cx.with_index(ci, |cx| {
                    cx.err("control points must be finite and within -100000..=100000");
                });
                if cx.should_stop() {
                    return;
                }
            }
        }
    });
}

fn check_object_motion_paths(cx: &mut Ctx<'_>, o: &Object) {
    if o.motion_paths.is_empty() {
        return;
    }
    cx.with_field("motion_paths", |cx| {
        if o.motion_paths.len() > 20 {
            cx.err("object has more than 20 motion paths");
            if cx.should_stop() {
                return;
            }
        }
        let mut path_ids = BTreeSet::new();
        for (i, path) in o.motion_paths.iter().enumerate() {
            cx.with_index(i, |cx| {
                if !valid_name(&path.id) {
                    cx.err_at(
                        "id",
                        format!("path id {:?} must be 1-128 chars of [A-Za-z0-9_-]", path.id),
                    );
                }
                if !path_ids.insert(path.id.as_str()) {
                    cx.err_at(
                        "id",
                        format!(
                            "duplicate motion path id {:?} on object {:?}",
                            path.id, o.id
                        ),
                    );
                }
                if path.duration_ms == 0 || path.duration_ms > 60000 {
                    cx.err_at("duration_ms", "motion path duration_ms must be 1..=60000");
                }
                if path
                    .start_ms
                    .is_some_and(|ms| ms > crate::MAX_TIMELINE_DURATION_MS)
                {
                    cx.err_at(
                        "start_ms",
                        format!(
                            "motion path start_ms must be at most {}",
                            crate::MAX_TIMELINE_DURATION_MS
                        ),
                    );
                }
                if path.points.len() < 2 || path.points.len() > 100 {
                    cx.err_at("points", "motion path must have 2..=100 points");
                }
                if !cx.should_stop() && !path.points.is_empty() {
                    cx.with_field("points", |cx| {
                        for (pi, pt) in path.points.iter().enumerate() {
                            if !pt.x.is_finite()
                                || !pt.y.is_finite()
                                || pt.x < -100_000.0
                                || pt.x > 100_000.0
                                || pt.y < -100_000.0
                                || pt.y > 100_000.0
                            {
                                cx.with_index(pi, |cx| {
                                    cx.err(
                                        "path coordinates must be finite and within -100000..=100000",
                                    );
                                });
                                if cx.should_stop() {
                                    return;
                                }
                            }
                        }
                    });
                }
                if !cx.should_stop() && !path.controls.is_empty() {
                    let segments = path.points.len().saturating_sub(1);
                    if path.controls.len() != segments {
                        cx.err_at(
                            "controls",
                            format!(
                                "motion path controls must be empty or one per segment ({segments})"
                            ),
                        );
                    }
                    if !cx.should_stop() {
                        check_motion_controls(cx, &path.controls);
                    }
                }
                if !cx.skip_warnings
                    && !cx.should_stop()
                    && path.relative
                    && let Some(first) = path.points.first()
                    && (first.x != 0.0 || first.y != 0.0)
                    // A path that ends at {0,0} brings the object in to where it sits.
                    && path.points.last().is_none_or(|l| l.x != 0.0 || l.y != 0.0)
                    && first.x.is_finite()
                    && first.y.is_finite()
                {
                    cx.warn_at("points/0", "relative motion path should start or end at {0,0}");
                }
            });
            if cx.should_stop() {
                return;
            }
        }
    });
}
