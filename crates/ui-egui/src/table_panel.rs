//! The Table settings panel (`docs/ui/panels.md`): Style, Layout, and Borders
//! sections opened by Table Tools ↘ launchers and editing a table cell.
//! Every edit dispatches an engine command (`table.*`) and reuses the inspector's
//! rows and columns / outer-inner border helpers.

use coursecraft_course::{
    Color, ObjectKind, Rect, TABLE_CELL_MARGIN, TABLE_PRESETS, TableBorders, TablePreset, TableRow,
    TableStyle, TextInsets, VAlign, table_cell_owners,
};
use egui::{DragValue, RichText, Ui};
use serde_json::{Value as Json, json};

use crate::Editor;
use crate::panels::{Section, section_header};
use crate::properties::table_chart::{
    show_table_outer_inner_borders, show_table_rows_columns_controls,
};
use crate::properties::{
    PropertiesState, inspector_row, inspector_separator, is_committed, prepare, show_color_field,
};
use crate::ribbon::contextual::{TablePen, resized};

const SELECT_TABLE_REASON: &str = "Select a table to edit table settings.";

/// Sentence-case border presets shown in the Table settings panel.
const PANEL_BORDER_PRESETS: [(&str, &str); 9] = [
    ("All borders", "all"),
    ("Outside", "outside"),
    ("Inside", "inside"),
    ("Top", "top"),
    ("Bottom", "bottom"),
    ("Left", "left"),
    ("Right", "right"),
    ("Inside horizontal", "inside_horizontal"),
    ("Inside vertical", "inside_vertical"),
];

struct SelectedTable {
    slide_id: String,
    object_id: String,
    frame: Rect,
    columns: Vec<f32>,
    rows: Vec<TableRow>,
    borders: TableBorders,
    header_row: bool,
    total_row: bool,
    first_column: bool,
    last_column: bool,
    banded_rows: bool,
    banded_columns: bool,
    style: Option<TableStyle>,
}

/// Draw the Table settings panel's body.
pub fn show(editor: &mut Editor, ui: &mut Ui) {
    prepare(editor, ui);
    let mut actions: Vec<(&'static str, Json)> = Vec::new();

    let slide_id = editor.selection.slide.clone();
    let theme_accent = editor.session.course.theme.accent.0.clone();
    let selected = selected_table(editor, &slide_id);
    let selected_cell = selected.as_ref().and_then(|t| {
        let (r, c) = editor
            .ui
            .inline_edit
            .as_ref()
            .and_then(|e| (e.slide == t.slide_id && e.object == t.object_id).then_some(e.cell))
            .flatten()
            .or(editor.ui.table_cell)
            .filter(|&(r, c)| r < t.rows.len() && c < t.columns.len())?;
        let owners = table_cell_owners(&t.rows, t.columns.len());
        owners
            .get(r)
            .and_then(|row| row.get(c))
            .copied()
            .flatten()
            .or(Some((r, c)))
    });

    let disabled_reason = if selected.is_none() {
        Some(SELECT_TABLE_REASON)
    } else if editor.ui.editing_state.is_some() {
        Some(crate::STATE_LOCK_TOOLTIP)
    } else {
        None
    };

    if let Some(reason) = disabled_reason {
        let margin = coursecraft_render::PANEL_MARGIN as i8;
        egui::Frame::NONE
            .inner_margin(egui::Margin {
                left: margin,
                right: margin,
                top: margin,
                bottom: 0,
            })
            .show(ui, |ui| {
                ui.label(
                    RichText::new(crate::tl!(reason))
                        .color(coursecraft_render::palette(ui.ctx()).text_secondary)
                        .size(coursecraft_render::SIZE_SMALL),
                );
            });
    }

    egui::ScrollArea::vertical()
        .id_salt("table_panel_scroll")
        .max_height(ui.available_height())
        .animated(false)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::same(coursecraft_render::PANEL_MARGIN as i8))
                .show(ui, |ui| {
                    let mut panels_state = std::mem::take(&mut editor.ui.panels);
                    let enabled = disabled_reason.is_none();
                    ui.add_enabled_ui(enabled, |ui| {
                        section_header(&mut panels_state, ui, Section::TableStyle);
                        show_style_section(ui, selected.as_ref(), &theme_accent, &mut actions);

                        inspector_separator(ui);
                        section_header(&mut panels_state, ui, Section::TableLayout);
                        show_layout_section(ui, selected.as_ref(), selected_cell, &mut actions);

                        inspector_separator(ui);
                        section_header(&mut panels_state, ui, Section::TableBorders);
                        show_borders_section(
                            ui,
                            editor,
                            selected.as_ref(),
                            selected_cell,
                            &mut actions,
                        );
                    })
                    .response
                    .on_disabled_hover_text(crate::tl!(
                        disabled_reason.unwrap_or(SELECT_TABLE_REASON)
                    ));

                    editor.ui.panels = panels_state;
                });
        });

    for (cmd, params) in actions {
        editor.run(cmd, params);
    }
}

fn selected_table(editor: &Editor, slide_id: &str) -> Option<SelectedTable> {
    let oid = editor.selection.object.as_ref()?;
    let slide = editor.session.course.slide(slide_id)?;
    let (obj, _) = slide.object(oid)?;
    let ObjectKind::Table {
        columns,
        rows,
        borders,
        header_row,
        total_row,
        first_column,
        last_column,
        banded_rows,
        banded_columns,
        style,
        ..
    } = &obj.kind
    else {
        return None;
    };
    Some(SelectedTable {
        slide_id: slide_id.to_owned(),
        object_id: obj.id.clone(),
        frame: obj.frame,
        columns: columns.clone(),
        rows: rows.clone(),
        borders: borders.clone(),
        header_row: *header_row,
        total_row: *total_row,
        first_column: *first_column,
        last_column: *last_column,
        banded_rows: *banded_rows,
        banded_columns: *banded_columns,
        style: style.clone(),
    })
}

fn show_style_section(
    ui: &mut Ui,
    table: Option<&SelectedTable>,
    theme_accent: &str,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let options = [
        (
            "Header row",
            "header_row",
            table.is_some_and(|t| t.header_row),
        ),
        (
            "Banded rows",
            "banded_rows",
            table.is_some_and(|t| t.banded_rows),
        ),
        ("Total row", "total_row", table.is_some_and(|t| t.total_row)),
        (
            "First column",
            "first_column",
            table.is_some_and(|t| t.first_column),
        ),
        (
            "Last column",
            "last_column",
            table.is_some_and(|t| t.last_column),
        ),
        (
            "Banded columns",
            "banded_columns",
            table.is_some_and(|t| t.banded_columns),
        ),
    ];
    for (label, key, mut value) in options {
        inspector_row(ui, label, |ui| {
            if ui.checkbox(&mut value, "").changed()
                && let Some(t) = table
            {
                actions.push((
                    "table.set_options",
                    json!({ "slide": t.slide_id, "object": t.object_id, key: value }),
                ));
            }
        });
    }

    let current_style = table.and_then(|t| t.style.as_ref());
    let current_preset_label = current_style.map_or("No style", |s| s.preset.label());
    let active_color = current_style.map_or(theme_accent, |s| s.color.0.as_str());

    inspector_row(ui, "Table style", |ui| {
        egui::ComboBox::from_id_salt("table_panel_style_preset")
            .selected_text(crate::tl!(current_preset_label))
            .show_ui(ui, |ui| {
                let is_none = current_style.is_none();
                if ui
                    .selectable_label(is_none, crate::tl!("No style"))
                    .clicked()
                    && !is_none
                    && let Some(t) = table
                {
                    actions.push((
                        "table.set_style",
                        json!({ "slide": t.slide_id, "object": t.object_id, "style": null }),
                    ));
                }
                for preset in TABLE_PRESETS {
                    let selected = current_style.is_some_and(|s| s.preset == preset);
                    if ui
                        .selectable_label(selected, crate::tl!(preset.label()))
                        .clicked()
                        && !selected
                        && let Some(t) = table
                    {
                        actions.push((
                            "table.set_style",
                            json!({
                                "slide": t.slide_id,
                                "object": t.object_id,
                                "style": { "preset": preset, "color": active_color },
                            }),
                        ));
                    }
                }
            });
    });

    if let Some(style) = current_style {
        show_style_color_row(ui, table, style.preset, &style.color.0, actions);
    }
}

fn normalize_hex(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if let Some(rgb) = trimmed.strip_prefix('#')
        && let [r, g, b] = rgb.as_bytes()
        && [r, g, b].into_iter().all(u8::is_ascii_hexdigit)
    {
        let expanded = format!(
            "#{0}{0}{1}{1}{2}{2}",
            char::from(*r),
            char::from(*g),
            char::from(*b),
        );
        return coursecraft_render::parse_color(&Color(expanded))
            .map(crate::properties::color_to_hex);
    }
    coursecraft_render::parse_color(&Color(trimmed.to_owned())).map(crate::properties::color_to_hex)
}

fn pen_line(pen: &TablePen) -> Json {
    let color = normalize_hex(&pen.color).unwrap_or_else(|| "#000000".to_owned());
    json!({ "color": color, "width": pen.width })
}

fn scoped_committed_value<K>(
    ui: &mut Ui,
    salt: &'static str,
    scope: K,
    current: f32,
    range: std::ops::RangeInclusive<f32>,
) -> Option<f32>
where
    K: std::hash::Hash + std::fmt::Debug + Clone + PartialEq + Send + Sync + 'static,
{
    let tracker_id = egui::Id::unique((salt, "scope"));
    ui.data_mut(|d| {
        if let Some(prev) = d.get_temp::<K>(tracker_id)
            && prev != scope
        {
            d.remove::<f32>(egui::Id::unique((salt, prev)));
        }
        d.insert_temp(tracker_id, scope.clone());
    });
    let id = egui::Id::unique((salt, &scope));
    ui.push_id((salt, &scope), |ui| {
        crate::grid_panel::committed_value(ui, id, current, range)
    })
    .inner
}

fn show_style_color_row(
    ui: &mut Ui,
    table: Option<&SelectedTable>,
    preset: TablePreset,
    model_hex: &str,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let scope = table.map(|t| (t.slide_id.clone(), t.object_id.clone()));
    let state_id = egui::Id::unique("table_panel_style_color_state");
    let mut hex = ui.data_mut(|d| {
        let entry = d.get_temp_mut_or_insert_with(state_id, || {
            (scope.clone(), model_hex.to_owned(), model_hex.to_owned())
        });
        if entry.0 != scope || entry.1 != model_hex {
            entry.0.clone_from(&scope);
            entry.1 = model_hex.to_owned();
            entry.2 = model_hex.to_owned();
        }
        entry.2.clone()
    });
    inspector_row(ui, "Style colour", |ui| {
        ui.push_id(&scope, |ui| {
            let (response, _) = show_color_field(ui, "", &mut hex, "table_panel_style_color");
            if is_committed(&response, ui)
                && let Some(t) = table
                && let Some(canonical) = normalize_hex(&hex)
            {
                hex.clone_from(&canonical);
                actions.push((
                    "table.set_style",
                    json!({
                        "slide": t.slide_id,
                        "object": t.object_id,
                        "style": { "preset": preset, "color": canonical },
                    }),
                ));
            }
            ui.data_mut(|d| {
                d.insert_temp(state_id, (scope.clone(), model_hex.to_owned(), hex));
            });
        });
    });
}

fn show_layout_section(
    ui: &mut Ui,
    table: Option<&SelectedTable>,
    selected_cell: Option<(usize, usize)>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    if let Some(t) = table {
        show_table_rows_columns_controls(
            ui,
            &t.slide_id,
            &t.object_id,
            t.columns.len(),
            t.rows.len(),
            selected_cell,
            actions,
        );
    } else {
        show_table_rows_columns_controls(ui, "", "", 1, 1, None, actions);
    }

    inspector_separator(ui);
    show_size_controls(ui, table, selected_cell, actions);
    inspector_separator(ui);
    show_alignment_and_margins(ui, table, selected_cell, actions);
    inspector_separator(ui);
    show_merge_split_controls(ui, table, selected_cell, actions);
}

fn show_size_controls(
    ui: &mut Ui,
    table: Option<&SelectedTable>,
    selected_cell: Option<(usize, usize)>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let row_fracs: Vec<f32> =
        table.map_or_else(Vec::new, |t| t.rows.iter().map(|r| r.height).collect());
    let col_fracs: Vec<f32> = table.map_or_else(Vec::new, |t| t.columns.clone());

    let can_row_h = table.is_some_and(|t| t.rows.len() >= 2) && selected_cell.is_some();
    let row_h = table.zip(selected_cell).map_or(0.0, |(t, (r, _))| {
        row_fracs.get(r).copied().unwrap_or(0.0) * t.frame.h
    });
    let row_scope = table.map(|t| {
        (
            t.slide_id.clone(),
            t.object_id.clone(),
            selected_cell.map(|(r, _)| r),
        )
    });
    inspector_row(ui, "Row height", |ui| {
        ui.add_enabled_ui(can_row_h, |ui| {
            if let Some(val) =
                scoped_committed_value(ui, "table_panel_row_h", row_scope, row_h, 1.0..=10_000.0)
                && let (Some(t), Some((r, _))) = (table, selected_cell)
                && let Some(next) = resized(&row_fracs, r, val, t.frame.h)
            {
                actions.push((
                    "table.resize",
                    json!({ "slide": t.slide_id, "object": t.object_id, "rows": next }),
                ));
            }
        })
        .response
        .on_disabled_hover_text(crate::tl!(
            "Select a cell in a table with at least two rows"
        ));
    });

    let can_col_w = table.is_some_and(|t| t.columns.len() >= 2) && selected_cell.is_some();
    let col_w = table.zip(selected_cell).map_or(0.0, |(t, (_, c))| {
        col_fracs.get(c).copied().unwrap_or(0.0) * t.frame.w
    });
    let col_scope = table.map(|t| {
        (
            t.slide_id.clone(),
            t.object_id.clone(),
            selected_cell.map(|(_, c)| c),
        )
    });
    inspector_row(ui, "Column width", |ui| {
        ui.add_enabled_ui(can_col_w, |ui| {
            if let Some(val) =
                scoped_committed_value(ui, "table_panel_col_w", col_scope, col_w, 1.0..=10_000.0)
                && let (Some(t), Some((_, c))) = (table, selected_cell)
                && let Some(next) = resized(&col_fracs, c, val, t.frame.w)
            {
                actions.push((
                    "table.resize",
                    json!({ "slide": t.slide_id, "object": t.object_id, "columns": next }),
                ));
            }
        })
        .response
        .on_disabled_hover_text(crate::tl!(
            "Select a cell in a table with at least two columns"
        ));
    });

    ui.horizontal_wrapped(|ui| {
        let can_dist_rows = table.is_some_and(|t| t.rows.len() >= 2);
        if ui
            .add_enabled(
                can_dist_rows,
                egui::Button::new(crate::tl!("Distribute rows")),
            )
            .on_disabled_hover_text(crate::tl!("Table must have at least two rows"))
            .clicked()
            && let Some(t) = table
        {
            #[allow(clippy::cast_precision_loss)]
            let share = 1.0 / t.rows.len().max(1) as f32;
            actions.push((
                "table.resize",
                json!({
                    "slide": t.slide_id,
                    "object": t.object_id,
                    "rows": vec![share; t.rows.len()],
                }),
            ));
        }
        let can_dist_cols = table.is_some_and(|t| t.columns.len() >= 2);
        if ui
            .add_enabled(
                can_dist_cols,
                egui::Button::new(crate::tl!("Distribute columns")),
            )
            .on_disabled_hover_text(crate::tl!("Table must have at least two columns"))
            .clicked()
            && let Some(t) = table
        {
            #[allow(clippy::cast_precision_loss)]
            let share = 1.0 / t.columns.len().max(1) as f32;
            actions.push((
                "table.resize",
                json!({
                    "slide": t.slide_id,
                    "object": t.object_id,
                    "columns": vec![share; t.columns.len()],
                }),
            ));
        }
    });
}

fn target_range(
    table: &SelectedTable,
    selected_cell: Option<(usize, usize)>,
) -> (usize, usize, usize, usize) {
    match selected_cell {
        Some((r, c)) => (r, c, 1, 1),
        None => (0, 0, table.rows.len(), table.columns.len()),
    }
}

fn show_alignment_and_margins(
    ui: &mut Ui,
    table: Option<&SelectedTable>,
    selected_cell: Option<(usize, usize)>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let active_cell = table.and_then(|t| {
        let (r, c) = selected_cell.unwrap_or((0, 0));
        t.rows.get(r).and_then(|row| row.cells.get(c))
    });
    let current_valign = active_cell.map(|c| c.valign);

    inspector_row(ui, "Vertical align", |ui| {
        ui.horizontal(|ui| {
            for (valign, label) in [
                (VAlign::Top, "Top"),
                (VAlign::Middle, "Middle"),
                (VAlign::Bottom, "Bottom"),
            ] {
                let on = current_valign == Some(valign);
                if ui.selectable_label(on, crate::tl!(label)).clicked()
                    && let Some(t) = table
                {
                    let (row, column, rows, columns) = target_range(t, selected_cell);
                    actions.push((
                        "table.format_cells",
                        json!({
                            "slide": t.slide_id,
                            "object": t.object_id,
                            "row": row,
                            "column": column,
                            "rows": rows,
                            "columns": columns,
                            "valign": valign,
                        }),
                    ));
                }
            }
        });
    });

    let current_margins = active_cell.and_then(|c| c.margins).unwrap_or(TextInsets {
        left: TABLE_CELL_MARGIN,
        top: TABLE_CELL_MARGIN,
        right: TABLE_CELL_MARGIN,
        bottom: TABLE_CELL_MARGIN,
    });
    let mut next_margins = current_margins;
    let mut changed = false;

    let margin_scope = table.map(|t| (t.slide_id.clone(), t.object_id.clone(), selected_cell));

    inspector_row(ui, "Margin top", |ui| {
        if let Some(v) = scoped_committed_value(
            ui,
            "table_panel_margin_top",
            margin_scope.clone(),
            current_margins.top,
            0.0..=200.0,
        ) {
            next_margins.top = v.clamp(0.0, 200.0);
            changed = true;
        }
    });
    inspector_row(ui, "Margin right", |ui| {
        if let Some(v) = scoped_committed_value(
            ui,
            "table_panel_margin_right",
            margin_scope.clone(),
            current_margins.right,
            0.0..=200.0,
        ) {
            next_margins.right = v.clamp(0.0, 200.0);
            changed = true;
        }
    });
    inspector_row(ui, "Margin bottom", |ui| {
        if let Some(v) = scoped_committed_value(
            ui,
            "table_panel_margin_bottom",
            margin_scope.clone(),
            current_margins.bottom,
            0.0..=200.0,
        ) {
            next_margins.bottom = v.clamp(0.0, 200.0);
            changed = true;
        }
    });
    inspector_row(ui, "Margin left", |ui| {
        if let Some(v) = scoped_committed_value(
            ui,
            "table_panel_margin_left",
            margin_scope,
            current_margins.left,
            0.0..=200.0,
        ) {
            next_margins.left = v.clamp(0.0, 200.0);
            changed = true;
        }
    });

    if changed && let Some(t) = table {
        let (row, column, rows, columns) = target_range(t, selected_cell);
        actions.push((
            "table.format_cells",
            json!({
                "slide": t.slide_id,
                "object": t.object_id,
                "row": row,
                "column": column,
                "rows": rows,
                "columns": columns,
                "margins": next_margins,
            }),
        ));
    }
}

fn can_merge_range(
    rows: &[TableRow],
    owners: &[Vec<Option<(usize, usize)>>],
    row: usize,
    column: usize,
    row_count: usize,
    column_count: usize,
) -> bool {
    let row_end = row.saturating_add(row_count);
    let col_end = column.saturating_add(column_count);
    if row_count == 0 || column_count == 0 || row_end > rows.len() {
        return false;
    }
    for r in row..row_end {
        for c in column..col_end {
            let Some((or, oc)) = owners
                .get(r)
                .and_then(|line| line.get(c))
                .copied()
                .flatten()
            else {
                continue;
            };
            let (sr, sc) =
                rows.get(or)
                    .and_then(|line| line.cells.get(oc))
                    .map_or((1, 1), |cell| {
                        (
                            usize::from(cell.row_span.max(1)),
                            usize::from(cell.col_span.max(1)),
                        )
                    });
            if or < row
                || oc < column
                || or.saturating_add(sr) > row_end
                || oc.saturating_add(sc) > col_end
            {
                return false;
            }
        }
    }
    true
}

fn show_merge_split_controls(
    ui: &mut Ui,
    table: Option<&SelectedTable>,
    selected_cell: Option<(usize, usize)>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let merge_info = table.zip(selected_cell).and_then(|(t, (r, c))| {
        let owners = table_cell_owners(&t.rows, t.columns.len());
        let (or, oc) = owners.get(r)?.get(c).copied().flatten()?;
        let cell = t.rows.get(or)?.cells.get(oc)?;
        let sr = usize::from(cell.row_span.max(1));
        let sc = usize::from(cell.col_span.max(1));
        let can_split = sr > 1 || sc > 1;
        let can_right = oc.saturating_add(sc) < t.columns.len()
            && can_merge_range(&t.rows, &owners, or, oc, sr, sc.saturating_add(1));
        let can_down = or.saturating_add(sr) < t.rows.len()
            && can_merge_range(&t.rows, &owners, or, oc, sr.saturating_add(1), sc);
        Some((t, or, oc, sr, sc, can_split, can_right, can_down))
    });

    let (can_split, can_right, can_down) = merge_info
        .as_ref()
        .map_or((false, false, false), |m| (m.5, m.6, m.7));

    let no_cell_tip = crate::tl!("Select a table cell first");
    let split_tip = if selected_cell.is_none() {
        no_cell_tip
    } else {
        crate::tl!("Select a merged cell to split")
    };
    let merge_tip = if selected_cell.is_none() {
        no_cell_tip
    } else {
        crate::tl!("No adjacent cell available to merge")
    };

    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(can_right, egui::Button::new(crate::tl!("Merge right")))
            .on_disabled_hover_text(merge_tip)
            .clicked()
            && let Some((t, or, oc, sr, sc, ..)) = merge_info
        {
            actions.push((
                "table.merge",
                json!({
                    "slide": t.slide_id,
                    "object": t.object_id,
                    "row": or,
                    "column": oc,
                    "rows": sr,
                    "columns": sc.saturating_add(1),
                }),
            ));
        }
        if ui
            .add_enabled(can_down, egui::Button::new(crate::tl!("Merge down")))
            .on_disabled_hover_text(merge_tip)
            .clicked()
            && let Some((t, or, oc, sr, sc, ..)) = merge_info
        {
            actions.push((
                "table.merge",
                json!({
                    "slide": t.slide_id,
                    "object": t.object_id,
                    "row": or,
                    "column": oc,
                    "rows": sr.saturating_add(1),
                    "columns": sc,
                }),
            ));
        }
        if ui
            .add_enabled(can_split, egui::Button::new(crate::tl!("Split cell")))
            .on_disabled_hover_text(split_tip)
            .clicked()
            && let Some((t, or, oc, ..)) = merge_info
        {
            actions.push((
                "table.split",
                json!({
                    "slide": t.slide_id,
                    "object": t.object_id,
                    "row": or,
                    "column": oc,
                }),
            ));
        }
    });
}

fn show_borders_section(
    ui: &mut Ui,
    editor: &mut Editor,
    table: Option<&SelectedTable>,
    selected_cell: Option<(usize, usize)>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    inspector_row(ui, "Pen colour", |ui| {
        let (response, _) = show_color_field(
            ui,
            "",
            &mut editor.ui.table_pen.color,
            "table_panel_pen_color",
        );
        if is_committed(&response, ui) {
            editor.ui.table_pen.color =
                normalize_hex(&editor.ui.table_pen.color).unwrap_or_else(|| "#000000".to_owned());
        }
    });
    inspector_row(ui, "Pen width", |ui| {
        ui.add(
            DragValue::new(&mut editor.ui.table_pen.width)
                .speed(0.25)
                .range(0.5..=20.0)
                .suffix(" px"),
        );
    });

    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for (label, set) in PANEL_BORDER_PRESETS {
            if ui.button(crate::tl!(label)).clicked()
                && let Some(t) = table
            {
                let (row, column, rows, columns) = target_range(t, selected_cell);
                let line = pen_line(&editor.ui.table_pen);
                actions.push((
                    "table.format_cells",
                    json!({
                        "slide": t.slide_id,
                        "object": t.object_id,
                        "row": row,
                        "column": column,
                        "rows": rows,
                        "columns": columns,
                        "border": set,
                        "line": line,
                    }),
                ));
            }
        }
        if ui.button(crate::tl!("No border")).clicked()
            && let Some(t) = table
        {
            let (row, column, rows, columns) = target_range(t, selected_cell);
            actions.push((
                "table.format_cells",
                json!({
                    "slide": t.slide_id,
                    "object": t.object_id,
                    "row": row,
                    "column": column,
                    "rows": rows,
                    "columns": columns,
                    "border": "all",
                    "line": null,
                }),
            ));
        }
    });

    inspector_separator(ui);
    if let Some(t) = table {
        show_table_outer_inner_borders(
            ui,
            &mut editor.ui.properties,
            &t.slide_id,
            &t.object_id,
            &t.borders,
            actions,
        );
    } else {
        let mut dummy = PropertiesState::default();
        let empty = TableBorders::default();
        show_table_outer_inner_borders(ui, &mut dummy, "", "", &empty, actions);
    }
}
