//! Table cell, row/column, merge/split, and border commands.

use coursecraft_course::{
    CellBorders, Color, ObjectKind, Outline, Paragraph, TableBorders, TableCell, TableRow,
    TableStyle, TextInsets, TextRun, VAlign, align_paragraphs, apply_text_edit,
    normalize_table_fractions, table_cell_owners,
};
use serde_json::{Value as Json, json};

use super::{bad, find_object_mut, keep_valid, obj, opt, req, slide_mut, text, validate_color};
use crate::{EngineError, Result, Session};

/// The parts of one table a command may change.
struct TableMut<'a> {
    columns: &'a mut Vec<f32>,
    rows: &'a mut Vec<TableRow>,
    borders: &'a mut TableBorders,
    header_row: &'a mut bool,
    plain_header: &'a mut bool,
    total_row: &'a mut bool,
    first_column: &'a mut bool,
    last_column: &'a mut bool,
    banded_rows: &'a mut bool,
    banded_columns: &'a mut bool,
    style: &'a mut Option<TableStyle>,
}

fn table_mut<'a>(s: &'a mut Session, sid: &str, oid: &str, cmd: &str) -> Result<TableMut<'a>> {
    let slide = slide_mut(s, sid)?;
    let object = find_object_mut(slide, oid)?;
    match &mut object.kind {
        ObjectKind::Table {
            columns,
            rows,
            borders,
            header_row,
            plain_header,
            total_row,
            first_column,
            last_column,
            banded_rows,
            banded_columns,
            style,
        } => Ok(TableMut {
            columns,
            rows,
            borders,
            header_row,
            plain_header,
            total_row,
            first_column,
            last_column,
            banded_rows,
            banded_columns,
            style,
        }),
        _ => Err(bad(cmd, format!("object {oid:?} is not a table"))),
    }
}

fn normalize_row_heights(rows: &mut [TableRow]) {
    let mut heights: Vec<f32> = rows.iter().map(|row| row.height).collect();
    normalize_table_fractions(&mut heights);
    for (row, height) in rows.iter_mut().zip(heights) {
        row.height = height;
    }
}

pub(super) fn table_set_cell(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "table.set_cell";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let row: usize = req(C, p, "row")?;
    let column: usize = req(C, p, "column")?;
    let new_text: Option<String> = opt(C, p, "text")?;
    let runs: Option<Vec<TextRun>> = opt(C, p, "runs")?;
    let paragraphs: Option<Vec<Paragraph>> = opt(C, p, "paragraphs")?;
    let valign: Option<VAlign> = opt(C, p, "valign")?;

    let TableMut { rows, .. } = table_mut(s, &sid, &oid, C)?;
    let cell = rows
        .get_mut(row)
        .and_then(|line| line.cells.get_mut(column))
        .ok_or_else(|| EngineError::NotFound(format!("no table cell {row},{column}")))?;

    let text_was_set = new_text.is_some();
    if let Some(value) = new_text {
        let value = text(C, value, "text")?;
        let old_plain = if cell.runs.is_empty() {
            cell.text.clone()
        } else {
            cell.runs.iter().map(|run| run.text.as_str()).collect()
        };
        if runs.is_none() {
            cell.runs = apply_text_edit(&cell.runs, &old_plain, &value);
            cell.paragraphs = align_paragraphs(&old_plain, &cell.paragraphs, &value);
        }
        cell.text = value;
    }
    if let Some(runs) = runs {
        if runs.len() > 1000 {
            return Err(bad(C, "exceeded 1000 text runs"));
        }
        let joined: String = runs.iter().map(|run| run.text.as_str()).collect();
        if !text_was_set {
            cell.text = joined;
        }
        cell.runs = runs;
    }
    if let Some(paragraphs) = paragraphs {
        cell.paragraphs = paragraphs;
    }
    if let Some(valign) = valign {
        cell.valign = valign;
    }
    if let Some(value) = obj(C, p)?.get("fill") {
        cell.fill = match value {
            Json::Null => None,
            _ => {
                let fill: Color = serde_json::from_value(value.clone())
                    .map_err(|e| bad(C, format!("`fill`: {e}")))?;
                validate_color(C, &fill)?;
                Some(fill)
            }
        };
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn table_insert_row(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "table.insert_row";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let index: Option<usize> = opt(C, p, "index")?;
    let TableMut { columns, rows, .. } = table_mut(s, &sid, &oid, C)?;
    if rows.len() >= coursecraft_course::TABLE_MAX_AXIS {
        return Err(bad(C, "a table may have at most 50 rows"));
    }
    let at = index.unwrap_or(rows.len());
    if at > rows.len() {
        return Err(bad(C, "row index is past the end of the table"));
    }
    // Extend spans that cross the insertion line before adding the row.
    for (row_index, row) in rows.iter_mut().enumerate() {
        for cell in &mut row.cells {
            let span = usize::from(cell.row_span.max(1));
            if row_index < at && at < row_index.saturating_add(span) {
                cell.row_span = u8::try_from(span.saturating_add(1)).unwrap_or(u8::MAX);
            }
        }
    }
    let mut heights: Vec<f32> = rows.iter().map(|row| row.height).collect();
    normalize_table_fractions(&mut heights);
    let old_count = heights.len() as f32;
    let new_height = 1.0 / (old_count + 1.0);
    for (row, height) in rows.iter_mut().zip(heights) {
        row.height = height * old_count / (old_count + 1.0);
    }
    let cells = vec![TableCell::default(); columns.len()];
    rows.insert(
        at.min(rows.len()),
        TableRow {
            height: new_height,
            cells,
        },
    );
    normalize_row_heights(rows);
    keep_valid(s, was_valid)?;
    Ok(json!({ "index": at }))
}

pub(super) fn table_delete_row(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "table.delete_row";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let index: usize = req(C, p, "index")?;
    let TableMut { rows, .. } = table_mut(s, &sid, &oid, C)?;
    if rows.len() <= 1 {
        return Err(bad(C, "a table needs at least one row"));
    }
    if index >= rows.len() {
        return Err(EngineError::NotFound(format!("no table row {index}")));
    }
    for (row_index, row) in rows.iter_mut().enumerate() {
        for cell in &mut row.cells {
            let span = usize::from(cell.row_span.max(1));
            if row_index < index && index < row_index.saturating_add(span) {
                cell.row_span = u8::try_from(span.saturating_sub(1)).unwrap_or(1).max(1);
            }
        }
    }
    rows.remove(index);
    let max_span = rows.len().max(1);
    for row in rows.iter_mut() {
        for cell in &mut row.cells {
            cell.row_span = cell
                .row_span
                .min(u8::try_from(max_span).unwrap_or(u8::MAX))
                .max(1);
        }
    }
    normalize_row_heights(rows);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn table_insert_column(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "table.insert_column";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let index: Option<usize> = opt(C, p, "index")?;
    let TableMut { columns, rows, .. } = table_mut(s, &sid, &oid, C)?;
    if columns.len() >= coursecraft_course::TABLE_MAX_AXIS {
        return Err(bad(C, "a table may have at most 50 columns"));
    }
    let at = index.unwrap_or(columns.len());
    if at > columns.len() {
        return Err(bad(C, "column index is past the end of the table"));
    }
    for row in rows.iter_mut() {
        for (column, cell) in row.cells.iter_mut().enumerate() {
            let span = usize::from(cell.col_span.max(1));
            if column < at && at < column.saturating_add(span) {
                cell.col_span = u8::try_from(span.saturating_add(1)).unwrap_or(u8::MAX);
            }
        }
        row.cells
            .insert(at.min(row.cells.len()), TableCell::default());
    }
    let mut widths = std::mem::take(columns);
    normalize_table_fractions(&mut widths);
    let old_count = widths.len() as f32;
    let new_width = 1.0 / (old_count + 1.0);
    for width in &mut widths {
        *width *= old_count / (old_count + 1.0);
    }
    let at = at.min(widths.len());
    widths.insert(at, new_width);
    normalize_table_fractions(&mut widths);
    *columns = widths;
    keep_valid(s, was_valid)?;
    Ok(json!({ "index": at }))
}

pub(super) fn table_delete_column(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "table.delete_column";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let index: usize = req(C, p, "index")?;
    let TableMut { columns, rows, .. } = table_mut(s, &sid, &oid, C)?;
    if columns.len() <= 1 {
        return Err(bad(C, "a table needs at least one column"));
    }
    if index >= columns.len() {
        return Err(EngineError::NotFound(format!("no table column {index}")));
    }
    for row in rows.iter_mut() {
        for (column, cell) in row.cells.iter_mut().enumerate() {
            let span = usize::from(cell.col_span.max(1));
            if column < index && index < column.saturating_add(span) {
                cell.col_span = u8::try_from(span.saturating_sub(1)).unwrap_or(1).max(1);
            }
        }
        if index < row.cells.len() {
            row.cells.remove(index);
        }
        let max_span = row.cells.len().max(1);
        for cell in &mut row.cells {
            cell.col_span = cell
                .col_span
                .min(u8::try_from(max_span).unwrap_or(u8::MAX))
                .max(1);
        }
    }
    columns.remove(index);
    normalize_table_fractions(columns);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn table_resize(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "table.resize";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let new_columns: Option<Vec<f32>> = opt(C, p, "columns")?;
    let new_rows: Option<Vec<f32>> = opt(C, p, "rows")?;
    let TableMut { columns, rows, .. } = table_mut(s, &sid, &oid, C)?;
    if let Some(mut values) = new_columns {
        if values.len() != columns.len() || values.is_empty() {
            return Err(bad(C, "columns must have one fraction per column"));
        }
        if !values.iter().all(|value| value.is_finite() && *value > 0.0) {
            return Err(bad(C, "column fractions must be finite and above 0"));
        }
        normalize_table_fractions(&mut values);
        *columns = values;
    }
    if let Some(mut values) = new_rows {
        if values.len() != rows.len() || values.is_empty() {
            return Err(bad(C, "rows must have one fraction per row"));
        }
        if !values.iter().all(|value| value.is_finite() && *value > 0.0) {
            return Err(bad(C, "row fractions must be finite and above 0"));
        }
        normalize_table_fractions(&mut values);
        for (row, height) in rows.iter_mut().zip(values) {
            row.height = height;
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn table_merge(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "table.merge";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let row: usize = req(C, p, "row")?;
    let column: usize = req(C, p, "column")?;
    let row_count: usize = req(C, p, "rows")?;
    let column_count: usize = req(C, p, "columns")?;
    let TableMut { columns, rows, .. } = table_mut(s, &sid, &oid, C)?;
    let row_end = row.saturating_add(row_count);
    let column_end = column.saturating_add(column_count);
    if row_count == 0 || column_count == 0 || row_end > rows.len() || column_end > columns.len() {
        return Err(bad(C, "the merged range must lie inside the table"));
    }
    let owners = table_cell_owners(rows, columns.len());
    if owners
        .get(row)
        .and_then(|line| line.get(column))
        .copied()
        .flatten()
        != Some((row, column))
    {
        return Err(bad(C, "the merge anchor is covered by another merge"));
    }
    // A merge may swallow merges that lie wholly inside the new range. A cell
    // that another merge owns from outside the range would be covered twice.
    for covered_row in row..row_end {
        for covered_column in column..column_end {
            let Some((owner_row, owner_column)) = owners
                .get(covered_row)
                .and_then(|line| line.get(covered_column))
                .copied()
                .flatten()
            else {
                continue;
            };
            let (span_rows, span_columns) = rows
                .get(owner_row)
                .and_then(|line| line.cells.get(owner_column))
                .map_or((1, 1), |cell| {
                    (
                        usize::from(cell.row_span.max(1)),
                        usize::from(cell.col_span.max(1)),
                    )
                });
            let inside = owner_row >= row
                && owner_column >= column
                && owner_row.saturating_add(span_rows) <= row_end
                && owner_column.saturating_add(span_columns) <= column_end;
            if !inside {
                return Err(bad(
                    C,
                    "the merged range overlaps another merged cell; split it first",
                ));
            }
        }
    }
    for covered_row in row..row_end {
        for covered_column in column..column_end {
            let Some(cell) = rows
                .get_mut(covered_row)
                .and_then(|line| line.cells.get_mut(covered_column))
            else {
                continue;
            };
            if (covered_row, covered_column) != (row, column) {
                *cell = TableCell::default();
            }
        }
    }
    let Some(anchor) = rows
        .get_mut(row)
        .and_then(|line| line.cells.get_mut(column))
    else {
        return Err(bad(C, "the merge anchor is missing"));
    };
    anchor.row_span = u8::try_from(row_count).unwrap_or(u8::MAX).max(1);
    anchor.col_span = u8::try_from(column_count).unwrap_or(u8::MAX).max(1);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn table_split(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "table.split";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let row: usize = req(C, p, "row")?;
    let column: usize = req(C, p, "column")?;
    let TableMut { columns, rows, .. } = table_mut(s, &sid, &oid, C)?;
    let owners = table_cell_owners(rows, columns.len());
    let Some(owner) = owners
        .get(row)
        .and_then(|line| line.get(column))
        .copied()
        .flatten()
    else {
        return Err(EngineError::NotFound(format!(
            "no table cell {row},{column}"
        )));
    };
    let Some(cell) = rows
        .get_mut(owner.0)
        .and_then(|line| line.cells.get_mut(owner.1))
    else {
        return Err(EngineError::NotFound(format!(
            "no table cell {row},{column}"
        )));
    };
    cell.row_span = 1;
    cell.col_span = 1;
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn table_set_borders(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "table.set_borders";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let has_outer = obj(C, p)?.contains_key("outer");
    let has_inner = obj(C, p)?.contains_key("inner");
    let outer: Option<coursecraft_course::Outline> =
        if has_outer { opt(C, p, "outer")? } else { None };
    let inner: Option<coursecraft_course::Outline> =
        if has_inner { opt(C, p, "inner")? } else { None };
    let TableMut { borders, .. } = table_mut(s, &sid, &oid, C)?;
    if has_outer {
        borders.outer = outer;
    }
    if has_inner {
        borders.inner = inner;
    }
    if has_outer || has_inner {
        // Setting the table's own lines hands the grid back to them: with
        // both cleared again the style's edges show as they did before.
        borders.hide_style_edges = false;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn table_set_header_row(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "table.set_header_row";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let header_row: bool = req(C, p, "header_row")?;
    let TableMut {
        header_row: current,
        ..
    } = table_mut(s, &sid, &oid, C)?;
    *current = header_row;
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn table_set_options(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "table.set_options";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let header: Option<bool> = opt(C, p, "header_row")?;
    let plain: Option<bool> = opt(C, p, "plain_header")?;
    let total: Option<bool> = opt(C, p, "total_row")?;
    let first_col: Option<bool> = opt(C, p, "first_column")?;
    let last_col: Option<bool> = opt(C, p, "last_column")?;
    let banded: Option<bool> = opt(C, p, "banded_rows")?;
    let banded_cols: Option<bool> = opt(C, p, "banded_columns")?;
    let t = table_mut(s, &sid, &oid, C)?;
    if let Some(value) = header {
        *t.header_row = value;
    }
    if let Some(value) = plain {
        *t.plain_header = value;
    }
    if let Some(value) = total {
        *t.total_row = value;
    }
    if let Some(value) = first_col {
        *t.first_column = value;
    }
    if let Some(value) = last_col {
        *t.last_column = value;
    }
    if let Some(value) = banded {
        *t.banded_rows = value;
    }
    if let Some(value) = banded_cols {
        *t.banded_columns = value;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// Apply or clear a built-in style. Applying one clears the cells' own fills
/// and edges and the table lines, so the style shows, unless `keep_cells` is
/// true.
pub(super) fn table_set_style(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "table.set_style";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let style: Option<TableStyle> = opt(C, p, "style")?;
    let keep_cells: bool = opt(C, p, "keep_cells")?.unwrap_or(false);
    if let Some(style) = &style {
        validate_color(C, &style.color)?;
    }
    let t = table_mut(s, &sid, &oid, C)?;
    if style.is_some() && !keep_cells {
        *t.borders = TableBorders::default();
        for cell in t.rows.iter_mut().flat_map(|row| row.cells.iter_mut()) {
            cell.fill = None;
            cell.borders = CellBorders::default();
        }
    }
    *t.style = style;
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// Which edges of a cell range a border change touches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum BorderSet {
    All,
    Outside,
    Inside,
    Top,
    Bottom,
    Left,
    Right,
    InsideHorizontal,
    InsideVertical,
}

/// Set the fill, margins, vertical alignment or edges of every cell in a
/// range. `rows` and `columns` count from `row` and `column` (default 1); a
/// covered cell is skipped, its anchor carries the format.
pub(super) fn table_format_cells(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "table.format_cells";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let row: usize = req(C, p, "row")?;
    let column: usize = req(C, p, "column")?;
    let row_count: usize = opt(C, p, "rows")?.unwrap_or(1);
    let column_count: usize = opt(C, p, "columns")?.unwrap_or(1);
    let map = obj(C, p)?;
    let fill: Option<Option<Color>> = match map.get("fill") {
        None => None,
        Some(Json::Null) => Some(None),
        Some(value) => {
            let color: Color = serde_json::from_value(value.clone())
                .map_err(|e| bad(C, format!("`fill`: {e}")))?;
            validate_color(C, &color)?;
            Some(Some(color))
        }
    };
    let margins: Option<Option<TextInsets>> = match map.get("margins") {
        None => None,
        Some(Json::Null) => Some(None),
        Some(value) => {
            let m: TextInsets = serde_json::from_value(value.clone())
                .map_err(|e| bad(C, format!("`margins`: {e}")))?;
            if ![m.left, m.top, m.right, m.bottom]
                .iter()
                .all(|v| v.is_finite() && (0.0..=500.0).contains(v))
            {
                return Err(bad(C, "margins must be finite and within 0..=500"));
            }
            Some(Some(m))
        }
    };
    let valign: Option<VAlign> = opt(C, p, "valign")?;
    let border_set: Option<BorderSet> = opt(C, p, "border")?;
    let line: Option<Outline> = if map.contains_key("line") {
        opt(C, p, "line")?
    } else {
        None
    };
    if border_set.is_some() && !map.contains_key("line") {
        return Err(bad(
            C,
            "`border` needs `line` (an outline, or null to clear)",
        ));
    }
    if let Some(line) = &line {
        validate_color(C, &line.color)?;
        if !line.width.is_finite() || !(0.0..=50.0).contains(&line.width) {
            return Err(bad(C, "line width must be finite and within 0..=50"));
        }
    }
    let t = table_mut(s, &sid, &oid, C)?;
    let (rows_len, columns_len) = (t.rows.len(), t.columns.len());
    if row >= rows_len || column >= columns_len || row_count == 0 || column_count == 0 {
        return Err(EngineError::NotFound(format!(
            "no table cell {row},{column}"
        )));
    }
    let row_end = row.saturating_add(row_count).min(rows_len);
    let column_end = column.saturating_add(column_count).min(columns_len);
    // Clearing every edge (Borders › No Border) also hides the edges the
    // table style would otherwise draw in their place.
    if border_set == Some(BorderSet::All) && line.is_none() {
        t.borders.hide_style_edges = true;
    }
    let owners = table_cell_owners(t.rows, columns_len);
    for r in row..row_end {
        for c in column..column_end {
            if owners
                .get(r)
                .and_then(|line| line.get(c))
                .copied()
                .flatten()
                != Some((r, c))
            {
                continue;
            }
            let Some(cell) = t.rows.get_mut(r).and_then(|line| line.cells.get_mut(c)) else {
                continue;
            };
            if let Some(fill) = &fill {
                cell.fill.clone_from(fill);
            }
            if let Some(margins) = margins {
                cell.margins = margins;
            }
            if let Some(valign) = valign {
                cell.valign = valign;
                cell.style.valign = valign;
            }
            let Some(set) = border_set else {
                continue;
            };
            let last_row = r.saturating_add(usize::from(cell.row_span.max(1))) >= row_end;
            let last_column = c.saturating_add(usize::from(cell.col_span.max(1))) >= column_end;
            // Top, right, bottom, left: whether this edge is on the range's rim.
            let rim = [r == row, last_column, last_row, c == column];
            let wanted: [bool; 4] = match set {
                BorderSet::All => [true; 4],
                BorderSet::Outside => rim,
                BorderSet::Inside => rim.map(|on| !on),
                BorderSet::Top => [rim[0], false, false, false],
                BorderSet::Right => [false, rim[1], false, false],
                BorderSet::Bottom => [false, false, rim[2], false],
                BorderSet::Left => [false, false, false, rim[3]],
                BorderSet::InsideHorizontal => [!rim[0], false, !rim[2], false],
                BorderSet::InsideVertical => [false, !rim[1], false, !rim[3]],
            };
            for (slot, on) in cell.borders.sides_mut().into_iter().zip(wanted) {
                if on {
                    slot.clone_from(&line);
                }
            }
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}
