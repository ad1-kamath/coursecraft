//! Tables: the `table` object and the grid it holds (`table` › `columns`,
//! `rows` › `tableRow` › `cells` › `tableCell` with its `style`).
//!
//! Column widths and row heights become fractions. Each cell keeps its own
//! fill, four edges, margins and vertical alignment, as the source stores them
//! explicitly per cell. Cells covered by a merge stay in the grid, empty.

use coursecraft_course::{TABLE_MAX_AXIS, TABLE_MAX_CELLS};
use serde_json::{Map, Value, json};

use super::colors::{Palette, resolve, to_hex};
use super::context::Ctx;
use super::objects::SlideCx;
use super::text;
use super::values::{flag, num_f32};
use crate::NoteKind;
use crate::model::Item;

/// Thinnest edge kept, in slide pixels.
const MIN_EDGE: f32 = 0.25;

/// The `kind` of a `table` object, or `None` (with a report note) when its grid
/// is missing or too large.
pub(crate) fn table_kind(cx: &mut Ctx<'_>, scx: &SlideCx<'_>, el: &Item) -> Option<Value> {
    let Some(grid) = el.child("table") else {
        cx.report.note(
            Some(scx.slide_no),
            NoteKind::Object,
            "table without a grid".to_string(),
        );
        return None;
    };
    let widths = sizes(grid.child("columns"), "tableColumn", "width");
    let rows: Vec<&Item> = grid
        .child("rows")
        .map(|r| r.children("tableRow").collect())
        .unwrap_or_default();
    let fits = !widths.is_empty()
        && !rows.is_empty()
        && widths.len() <= TABLE_MAX_AXIS
        && rows.len() <= TABLE_MAX_AXIS
        && widths.len().saturating_mul(rows.len()) <= TABLE_MAX_CELLS;
    if !fits {
        cx.report.note(
            Some(scx.slide_no),
            NoteKind::Object,
            format!("table of {} × {} cells", rows.len(), widths.len()),
        );
        return None;
    }
    let heights: Vec<f32> = rows
        .iter()
        .map(|r| {
            num_f32(r, "height")
                .filter(|h| h.is_finite() && *h > 0.0)
                .unwrap_or(1.0)
        })
        .collect();
    let columns = widths.len();
    let out_rows: Vec<Value> = rows
        .iter()
        .zip(fractions(&heights))
        .map(|(row, height)| {
            let mut cells: Vec<Value> = row
                .child("cells")
                .map(|c| {
                    c.children("tableCell")
                        .take(columns)
                        .map(|cell| table_cell(scx, cell))
                        .collect()
                })
                .unwrap_or_default();
            cells.resize_with(columns, || json!({ "text": "" }));
            json!({ "height": height, "cells": cells })
        })
        .collect();
    let mut kind = Map::new();
    kind.insert("type".into(), json!("table"));
    kind.insert("columns".into(), json!(fractions(&widths)));
    kind.insert("rows".into(), Value::Array(out_rows));
    // Every cell already stores the look `headerRow` and `bandedRows` gave it.
    // The header row keeps its meaning for screen readers but stays plain:
    // CourseCraft's default header look (bold text, accent wash) is left off,
    // as the published player draws neither. `bandedRows` means nothing
    // without a style, so it is not kept.
    if flag(grid, "headerRow") == Some(true) {
        kind.insert("header_row".into(), json!(true));
        kind.insert("plain_header".into(), json!(true));
    }
    Some(Value::Object(kind))
}

/// The `attr` sizes of `child` elements under `list`; a missing or bad size counts as 1.
fn sizes(list: Option<&Item>, child: &str, attr: &str) -> Vec<f32> {
    list.map(|l| {
        l.children(child)
            .map(|c| {
                num_f32(c, attr)
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(1.0)
            })
            .collect()
    })
    .unwrap_or_default()
}

/// Sizes as fractions of their sum.
fn fractions(sizes: &[f32]) -> Vec<f32> {
    let total: f32 = sizes.iter().sum();
    if !total.is_finite() || total <= 0.0 {
        let n = sizes.len().max(1);
        #[allow(clippy::cast_precision_loss)]
        let share = 1.0 / n as f32;
        return vec![share; sizes.len()];
    }
    sizes.iter().map(|s| s / total).collect()
}

/// One cell: its rich text, spans, and the look its `style` stores.
fn table_cell(scx: &SlideCx<'_>, cell: &Item) -> Value {
    let covered =
        flag(cell, "horizontalMerge") == Some(true) || flag(cell, "verticalMerge") == Some(true);
    let mut m = Map::new();
    let rich = (!covered)
        .then(|| cell.attr("text"))
        .flatten()
        .and_then(|t| text::read(t, scx.palette, scx.fonts));
    match rich {
        Some(t) => {
            m.insert("text".into(), json!(t.text));
            if !t.style.is_empty() {
                m.insert("style".into(), Value::Object(t.style));
            }
            if !t.runs.is_empty() {
                m.insert("runs".into(), Value::Array(t.runs));
            }
            if !t.paragraphs.is_empty() {
                m.insert("paragraphs".into(), Value::Array(t.paragraphs));
            }
        }
        None => {
            m.insert("text".into(), json!(""));
        }
    }
    if !covered {
        for (key, attr) in [("row_span", "rowSpan"), ("col_span", "columnSpan")] {
            if let Some(span) = num_f32(cell, attr).filter(|s| s.is_finite() && *s > 1.0) {
                // Bounded by the 50-row axis limit; validation clips past the grid.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let span = span.min(50.0) as u8;
                m.insert(key.into(), json!(span));
            }
        }
    }
    if let Some(style) = cell.child("style") {
        cell_style(scx.palette, style, &mut m);
    }
    Value::Object(m)
}

/// Fill, edges, margins and vertical alignment from a cell's `style`.
fn cell_style(palette: &Palette, style: &Item, m: &mut Map<String, Value>) {
    if let Some(valign) = match style.attr("verticalAlign") {
        Some("Middle" | "Center") => Some("middle"),
        Some("Bottom") => Some("bottom"),
        _ => None,
    } {
        m.insert("valign".into(), json!(valign));
        if let Some(Value::Object(s)) = m.get_mut("style") {
            s.insert("valign".into(), json!(valign));
        }
    }
    // An empty `fillColor` is no fill: the published player draws none.
    if let Some(color) = style.child("background").and_then(|b| b.child("fillColor")) {
        let fill = resolve(color.items(), palette).map_or_else(|| "#00000000".to_string(), to_hex);
        m.insert("fill".into(), json!(fill));
    }
    let mut edges = Map::new();
    for (key, tag) in [
        ("top", "topBorder"),
        ("right", "rightBorder"),
        ("bottom", "bottomBorder"),
        ("left", "leftBorder"),
    ] {
        if let Some(edge) = style.child(tag).and_then(|b| edge(palette, b)) {
            edges.insert(key.into(), edge);
        }
    }
    if !edges.is_empty() {
        m.insert("borders".into(), Value::Object(edges));
    }
    if let Some(margins) = style.child("margins") {
        let side = |a: &str| num_f32(margins, a).filter(|v| v.is_finite() && *v >= 0.0);
        if let (Some(l), Some(t), Some(r), Some(b)) = (side("l"), side("t"), side("r"), side("b")) {
            m.insert(
                "margins".into(),
                json!({ "left": l.min(500.0), "top": t.min(500.0), "right": r.min(500.0), "bottom": b.min(500.0) }),
            );
        }
    }
}

/// One cell edge (`weight`, `dashType`, colour in `themeColor`), or `None`
/// when it draws nothing.
fn edge(palette: &Palette, border: &Item) -> Option<Value> {
    let dash = match border.attr("dashType").unwrap_or("Solid") {
        // `Custom` with no dash pattern stored draws nothing in the published
        // player (only the solid bottom rules show).
        "None" | "Custom" => return None,
        "Dash" | "LongDash" | "DashLong" => "dash",
        "Dot" | "RoundDot" | "SquareDot" => "dot",
        "DashDot" | "LongDashDot" | "DashDotDot" => "dash_dot",
        _ => "solid",
    };
    let width = num_f32(border, "weight").filter(|w| w.is_finite() && *w >= MIN_EDGE)?;
    let color = border
        .child("themeColor")
        .and_then(|c| resolve(c.items(), palette))?;
    let mut line = json!({ "color": to_hex(color), "width": width.min(50.0) });
    if dash != "solid" {
        line["dash"] = json!(dash);
    }
    Some(line)
}
