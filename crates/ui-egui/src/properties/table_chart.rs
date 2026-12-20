use super::sections::more_link;
use super::{
    PropertiesState, inspector_row, inspector_section_header, inspector_separator, is_committed,
    shape_text::TextControlsOptions, show_color_field, show_paragraph_controls, show_text_controls,
};
use crate::panels::{PanelsState, Section};
use crate::ribbon::contextual::{TablePen, resized};
use coursecraft_course::{
    Color, Object, ObjectKind, Rect, TABLE_CELL_MARGIN, TABLE_PRESETS, TableBorders, TablePreset,
    TableRow, TableStyle, TextInsets, VAlign, table_cell_owners,
};
use egui::{DragValue, RichText, Ui};
use serde_json::{Value as Json, json};

/// What the Table section needs besides the selected object: the state behind its
/// More… link and the rows More… adds.
pub(super) struct TableMore<'a> {
    pub panels: &'a mut PanelsState,
    pub pen: &'a mut TablePen,
    pub theme_accent: &'a str,
    /// Edit-State Mode locks the table's own settings.
    pub state_locked: bool,
    /// The cell the author is typing in on the canvas, when there is one.
    pub inline_cell: Option<(usize, usize)>,
    /// The range of cells selected on the canvas, as (row, column, rows, columns).
    pub cell_range: Option<(usize, usize, usize, usize)>,
}

/// The Properties › Object › Table section's rows. Common: rows, columns and the
/// selected cell. More…: Style, Layout and Borders.
#[allow(clippy::too_many_arguments)]
pub(super) fn show_table_controls(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    obj: &Object,
    selected_cell: Option<(usize, usize)>,
    font_families: &[String],
    slides: &[(String, String)],
    actions: &mut Vec<(&'static str, Json)>,
    system_fonts: Option<&[crate::SystemFontChoice]>,
    font_requests: &mut Vec<crate::EditorRequest>,
    more: TableMore<'_>,
) {
    let Some(mut table) = SelectedTable::from_object(slide_id, obj) else {
        return;
    };
    // A cell being typed in is the one the section edits, not the canvas range.
    if more.inline_cell.is_none() {
        table.range = more.cell_range;
    }
    let object_id = obj.id.as_str();
    let rows = table.rows.as_slice();
    if props.table_cell != selected_cell {
        props.table_cell = selected_cell;
        if let Some((row, column)) = selected_cell
            && let Some(cell) = rows.get(row).and_then(|line| line.cells.get(column))
        {
            props.text_body = cell.text.clone();
            props.text_size = cell.style.size;
            props.text_color = cell.style.color.0.clone();
            props.text_bold = cell.style.bold;
            props.text_italic = cell.style.italic;
            props.text_underline = cell.style.underline;
            props.text_align = cell.style.align;
            props.text_valign = cell.valign;
            props.table_cell_fill = cell
                .fill
                .as_ref()
                .map_or_else(|| "#FFFFFF".into(), |fill| fill.0.clone());
        }
    }

    show_table_rows_columns_controls(
        ui,
        slide_id,
        object_id,
        table.columns.len(),
        rows.len(),
        selected_cell,
        actions,
    );

    inspector_separator(ui);
    if let Some((row, column)) = selected_cell
        && let Some(cell) = rows.get(row).and_then(|line| line.cells.get(column))
    {
        inspector_section_header(ui, "Cell");
        inspector_row(ui, "Fill", |ui| {
            let (response, valid_color) =
                show_color_field(ui, "", &mut props.table_cell_fill, "prop_table_cell_fill");
            props.color_rect = Some(response.rect);
            if is_committed(&response, ui) && valid_color {
                actions.push((
                    "table.set_cell",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "row": row,
                        "column": column,
                        "fill": props.table_cell_fill.trim(),
                    }),
                ));
            }
        });
        let mut preview = None;
        if let Some(action) = show_text_controls(
            ui,
            props,
            slide_id,
            object_id,
            &cell.style,
            &cell.runs,
            &cell.text,
            "table_cell",
            font_families,
            Some((row, column)),
            None,
            false,
            TextControlsOptions {
                include_box_controls: true,
                ..Default::default()
            },
            system_fonts,
            font_requests,
            &mut preview,
        ) {
            actions.push(action);
        }
        if let Some((wid, cmd)) = preview {
            crate::drag_preview::submit_preview(ui.ctx(), wid, slide_id, vec![cmd]);
        }
        let mut para_preview = None;
        if let Some(action) = show_paragraph_controls(
            ui,
            props,
            slide_id,
            object_id,
            &cell.runs,
            &cell.paragraphs,
            slides,
            &cell.text,
            "table_cell",
            Some((row, column)),
            false,
            &mut para_preview,
        ) {
            actions.push(action);
        }
        if let Some((wid, cmd)) = para_preview {
            crate::drag_preview::submit_preview(ui.ctx(), wid, slide_id, vec![cmd]);
        }
    } else {
        inspector_row(ui, "Cell", |ui| {
            ui.label(
                RichText::new("Click a cell to edit its text and fill")
                    .color(coursecraft_render::palette(ui.ctx()).text_secondary)
                    .size(coursecraft_render::SIZE_SMALL),
            );
        });
    }

    if more_link(more.panels, ui, Section::ObjectTable) {
        let cell = more
            .inline_cell
            .or(selected_cell)
            .filter(|&(r, c)| r < table.rows.len() && c < table.columns.len())
            .map(|(r, c)| {
                let owners = table_cell_owners(&table.rows, table.columns.len());
                owners
                    .get(r)
                    .and_then(|line| line.get(c))
                    .copied()
                    .flatten()
                    .unwrap_or((r, c))
            });
        show_table_more(
            ui,
            props,
            &table,
            cell,
            more.pen,
            more.theme_accent,
            more.state_locked,
            actions,
        );
    }
}

/// The rows More… adds to the Table section.
#[allow(clippy::too_many_arguments)]
fn show_table_more(
    ui: &mut Ui,
    props: &mut PropertiesState,
    table: &SelectedTable,
    cell: Option<(usize, usize)>,
    pen: &mut TablePen,
    theme_accent: &str,
    state_locked: bool,
    actions: &mut Vec<(&'static str, Json)>,
) {
    if state_locked {
        ui.label(
            RichText::new(crate::tl!(crate::STATE_LOCK_TOOLTIP))
                .color(coursecraft_render::palette(ui.ctx()).text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        );
    }
    ui.add_enabled_ui(!state_locked, |ui| {
        inspector_separator(ui);
        inspector_section_header(ui, "Style");
        show_style_section(ui, Some(table), theme_accent, actions);

        inspector_separator(ui);
        inspector_section_header(ui, "Layout");
        show_size_controls(ui, Some(table), cell, actions);
        inspector_separator(ui);
        show_alignment_and_margins(ui, Some(table), cell, actions);
        inspector_separator(ui);
        show_merge_split_controls(ui, Some(table), cell, actions);

        inspector_separator(ui);
        inspector_section_header(ui, "Borders");
        show_borders_section(ui, props, pen, Some(table), cell, actions);
    });
}

/// Rows and Columns insert/delete controls of Properties › Object › Table.
pub(crate) fn show_table_rows_columns_controls(
    ui: &mut Ui,
    slide_id: &str,
    object_id: &str,
    columns_len: usize,
    rows_len: usize,
    selected_cell: Option<(usize, usize)>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let has_cell = selected_cell.is_some();
    let select_cell_tip = crate::tl!("Select a table cell first");

    inspector_separator(ui);
    inspector_section_header(ui, "Rows");
    inspector_row(ui, "Row", |ui| {
        if let Some((row, _)) = selected_cell {
            ui.label(format!(
                "{} of {}",
                row.saturating_add(1).min(rows_len.max(1)),
                rows_len
            ));
        } else {
            ui.label("—").on_hover_text(crate::tl!("No cell selected"));
        }
    });
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(has_cell, egui::Button::new(crate::tl!("Insert above")))
            .on_disabled_hover_text(select_cell_tip)
            .clicked()
            && let Some((row, _)) = selected_cell
        {
            actions.push((
                "table.insert_row",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "index": row.min(rows_len),
                }),
            ));
        }
        if ui
            .add_enabled(has_cell, egui::Button::new(crate::tl!("Insert below")))
            .on_disabled_hover_text(select_cell_tip)
            .clicked()
            && let Some((row, _)) = selected_cell
        {
            actions.push((
                "table.insert_row",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "index": row.saturating_add(1).min(rows_len),
                }),
            ));
        }
        let can_delete_row = has_cell && rows_len > 1;
        let delete_row_tip = if !has_cell {
            select_cell_tip
        } else {
            crate::tl!("A table must have at least one row")
        };
        if ui
            .add_enabled(can_delete_row, egui::Button::new(crate::tl!("Delete row")))
            .on_disabled_hover_text(delete_row_tip)
            .clicked()
            && let Some((row, _)) = selected_cell
        {
            actions.push((
                "table.delete_row",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "index": row.min(rows_len.saturating_sub(1)),
                }),
            ));
        }
    });

    inspector_separator(ui);
    inspector_section_header(ui, "Columns");
    inspector_row(ui, "Column", |ui| {
        if let Some((_, column)) = selected_cell {
            ui.label(format!(
                "{} of {}",
                column.saturating_add(1).min(columns_len.max(1)),
                columns_len
            ));
        } else {
            ui.label("—").on_hover_text(crate::tl!("No cell selected"));
        }
    });
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(has_cell, egui::Button::new(crate::tl!("Insert left")))
            .on_disabled_hover_text(select_cell_tip)
            .clicked()
            && let Some((_, column)) = selected_cell
        {
            actions.push((
                "table.insert_column",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "index": column.min(columns_len),
                }),
            ));
        }
        if ui
            .add_enabled(has_cell, egui::Button::new(crate::tl!("Insert right")))
            .on_disabled_hover_text(select_cell_tip)
            .clicked()
            && let Some((_, column)) = selected_cell
        {
            actions.push((
                "table.insert_column",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "index": column.saturating_add(1).min(columns_len),
                }),
            ));
        }
        let can_delete_col = has_cell && columns_len > 1;
        let delete_col_tip = if !has_cell {
            select_cell_tip
        } else {
            crate::tl!("A table must have at least one column")
        };
        if ui
            .add_enabled(
                can_delete_col,
                egui::Button::new(crate::tl!("Delete column")),
            )
            .on_disabled_hover_text(delete_col_tip)
            .clicked()
            && let Some((_, column)) = selected_cell
        {
            actions.push((
                "table.delete_column",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "index": column.min(columns_len.saturating_sub(1)),
                }),
            ));
        }
    });
}

/// Outer and Inner table border controls of Properties › Object › Table.
pub(crate) fn show_table_outer_inner_borders(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    object_id: &str,
    borders: &coursecraft_course::TableBorders,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let border_json = |enabled: bool, color: &str, width: f32| -> Json {
        if enabled {
            serde_json::json!({ "color": color.trim(), "width": width })
        } else {
            Json::Null
        }
    };
    inspector_row(ui, "Outer", |ui| {
        if ui.checkbox(&mut props.table_outer_enabled, "").changed() {
            actions.push((
                "table.set_borders",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "outer": border_json(
                        props.table_outer_enabled,
                        &props.table_outer_color,
                        props.table_outer_width,
                    ),
                }),
            ));
        }
        if props.table_outer_enabled {
            let (response, valid_color) = show_color_field(
                ui,
                "",
                &mut props.table_outer_color,
                "prop_table_outer_color",
            );
            props.color_rect = Some(response.rect);
            if is_committed(&response, ui) && valid_color {
                actions.push((
                    "table.set_borders",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "outer": {
                            "color": props.table_outer_color.trim(),
                            "width": props.table_outer_width,
                        },
                    }),
                ));
            }
        }
    });
    if props.table_outer_enabled {
        inspector_row(ui, "Outer width", |ui| {
            let orig_w = borders
                .outer
                .as_ref()
                .map_or(props.table_outer_width, |b| b.width);
            let response = ui.add(
                DragValue::new(&mut props.table_outer_width)
                    .speed(0.25)
                    .range(0.0..=50.0)
                    .suffix(" px"),
            );
            let mut w_val = props.table_outer_width;
            let valid = w_val.is_finite() && (w_val - orig_w).abs() > f32::EPSILON;
            let mut commit_cmd = None;
            crate::drag_preview::handle_drag(
                ui,
                &response,
                &mut w_val,
                orig_w,
                valid,
                slide_id,
                |width| {
                    (
                        "table.set_borders",
                        serde_json::json!({
                            "slide": slide_id,
                            "object": object_id,
                            "outer": {
                                "color": props.table_outer_color.trim(),
                                "width": width,
                            },
                        }),
                    )
                },
                &mut commit_cmd,
            );
            props.table_outer_width = w_val;
            if let Some(cmd) = commit_cmd {
                actions.push(cmd);
            }
        });
    }
    inspector_row(ui, "Inner", |ui| {
        if ui.checkbox(&mut props.table_inner_enabled, "").changed() {
            actions.push((
                "table.set_borders",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "inner": border_json(
                        props.table_inner_enabled,
                        &props.table_inner_color,
                        props.table_inner_width,
                    ),
                }),
            ));
        }
        if props.table_inner_enabled {
            let (response, valid_color) = show_color_field(
                ui,
                "",
                &mut props.table_inner_color,
                "prop_table_inner_color",
            );
            props.color_rect = Some(response.rect);
            if is_committed(&response, ui) && valid_color {
                actions.push((
                    "table.set_borders",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "inner": {
                            "color": props.table_inner_color.trim(),
                            "width": props.table_inner_width,
                        },
                    }),
                ));
            }
        }
    });
    if props.table_inner_enabled {
        inspector_row(ui, "Inner width", |ui| {
            let orig_w = borders
                .inner
                .as_ref()
                .map_or(props.table_inner_width, |b| b.width);
            let response = ui.add(
                DragValue::new(&mut props.table_inner_width)
                    .speed(0.25)
                    .range(0.0..=50.0)
                    .suffix(" px"),
            );
            let mut w_val = props.table_inner_width;
            let valid = w_val.is_finite() && (w_val - orig_w).abs() > f32::EPSILON;
            let mut commit_cmd = None;
            crate::drag_preview::handle_drag(
                ui,
                &response,
                &mut w_val,
                orig_w,
                valid,
                slide_id,
                |width| {
                    (
                        "table.set_borders",
                        serde_json::json!({
                            "slide": slide_id,
                            "object": object_id,
                            "inner": {
                                "color": props.table_inner_color.trim(),
                                "width": width,
                            },
                        }),
                    )
                },
                &mut commit_cmd,
            );
            props.table_inner_width = w_val;
            if let Some(cmd) = commit_cmd {
                actions.push(cmd);
            }
        });
    }
}

/// Sentence-case border presets shown in Properties › Object › Table.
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

pub(super) struct SelectedTable {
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
    /// The range of cells selected on the canvas, as (row, column, rows, columns).
    range: Option<(usize, usize, usize, usize)>,
}

impl SelectedTable {
    /// The table `obj` is, with the slide it sits on; `None` for any other kind.
    pub(super) fn from_object(slide_id: &str, obj: &Object) -> Option<Self> {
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
        Some(Self {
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
            range: None,
        })
    }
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
    match (selected_cell, table.range) {
        (Some(_), Some(range)) => range,
        (Some((r, c)), None) => (r, c, 1, 1),
        (None, _) => (0, 0, table.rows.len(), table.columns.len()),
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

    // With a cell selected the Cell controls hold its vertical alignment; with none,
    // this row sets it for the whole table.
    if selected_cell.is_none() {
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
    }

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
    props: &mut PropertiesState,
    pen: &mut TablePen,
    table: Option<&SelectedTable>,
    selected_cell: Option<(usize, usize)>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    inspector_row(ui, "Pen colour", |ui| {
        let (response, _) = show_color_field(ui, "", &mut pen.color, "table_panel_pen_color");
        if is_committed(&response, ui) {
            pen.color = normalize_hex(&pen.color).unwrap_or_else(|| "#000000".to_owned());
        }
    });
    inspector_row(ui, "Pen width", |ui| {
        ui.add(
            DragValue::new(&mut pen.width)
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
                let line = pen_line(pen);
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
        show_table_outer_inner_borders(ui, props, &t.slide_id, &t.object_id, &t.borders, actions);
    } else {
        let mut dummy = PropertiesState::default();
        let empty = TableBorders::default();
        show_table_outer_inner_borders(ui, &mut dummy, "", "", &empty, actions);
    }
}
