use super::sections::more_link;
use super::{
    PropertiesState, inspector_row, inspector_row_literal, inspector_section_header,
    inspector_separator, is_committed, shape_text::TextControlsOptions, show_color_field,
    show_paragraph_controls, show_text_controls,
};
use crate::panels::{PanelsState, Section};
use crate::ribbon::contextual::{TablePen, resized};
use coursecraft_course::{
    CellPlace, Color, DashStyle, Object, ObjectKind, Outline, Rect, TABLE_CELL_MARGIN,
    TABLE_MAX_AXIS, TABLE_PRESETS, TableBorders, TablePreset, TableRow, TableStyle,
    TableStyleOptions, TextInsets, VAlign, cell_look, table_cell_owners,
};
use egui::{
    Color32, DragValue, Painter, Pos2, Rect as ScreenRect, RichText, Sense, Stroke, Ui, pos2, vec2,
};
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
    /// Active canvas language when viewing a translation.
    pub lang: Option<crate::languages::PropertyLanguage<'a>>,
}

fn cell_text_field(row: usize, column: usize) -> String {
    format!("table/{row}/{column}/text")
}

/// Store the translation typed in the cell's Text box, if that box still holds
/// the draft of this cell as it was filled. Main-language cells are stored as
/// they are typed.
pub(super) fn flush_cell_translation(
    props: &PropertiesState,
    slide_id: &str,
    object_id: &str,
    (row, column): (usize, usize),
    lang: Option<crate::languages::PropertyLanguage<'_>>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let Some(language) = lang else {
        return;
    };
    let current = language.object(slide_id, object_id, &cell_text_field(row, column));
    if current.is_some() && current == props.table_cell_translation {
        crate::languages::PropertyLanguage::flush_field(current, &props.text_body, actions);
    }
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
    // The cell every part of the section edits: the inline cell when typing,
    // else the canvas selection, mapped to the owner of a covered merged cell.
    let owners = table_cell_owners(rows, table.columns.len());
    let resolved_cell = more
        .inline_cell
        .or(selected_cell)
        .filter(|&(r, c)| r < rows.len() && c < table.columns.len())
        .map(|(r, c)| {
            owners
                .get(r)
                .and_then(|line| line.get(c))
                .copied()
                .flatten()
                .unwrap_or((r, c))
        });
    // The buffers follow the cell's owner as well as its coordinate: the same
    // coordinate on another table (or slide) is a different cell. They also
    // follow the model text when it changes under them (undo, for one), as
    // the shape-text sync does for every other object.
    let cell_owner = resolved_cell.map(|_| (slide_id.to_owned(), object_id.to_owned()));
    let identity_changed =
        props.table_cell != resolved_cell || props.table_cell_owner != cell_owner;
    // A translation typed for the cell left behind is stored before the buffer
    // takes the new cell's words.
    if identity_changed
        && let Some(cell) = props.table_cell
        && props.table_cell_owner == cell_owner
    {
        flush_cell_translation(props, slide_id, object_id, cell, more.lang, actions);
    }
    props.table_cell = resolved_cell;
    props.table_cell_owner = cell_owner;
    let cell_tr = resolved_cell.and_then(|(row, column)| {
        more.lang
            .and_then(|l| l.object(slide_id, object_id, &cell_text_field(row, column)))
    });
    let translation_changed = props.table_cell_translation != cell_tr;
    props.table_cell_translation.clone_from(&cell_tr);
    if let Some((row, column)) = resolved_cell
        && let Some(cell) = rows.get(row).and_then(|line| line.cells.get(column))
    {
        let synced_text = match &cell_tr {
            Some(crate::languages::PropertyTranslation::Unit { value, .. }) => value.as_str(),
            Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => "",
            None => cell.text.as_str(),
        };
        if identity_changed {
            props.text_body = synced_text.to_owned();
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
        } else if translation_changed || (cell_tr.is_none() && props.text_body != synced_text) {
            props.text_body = synced_text.to_owned();
        }
    }

    if more.state_locked {
        ui.label(
            RichText::new(crate::tl!(crate::STATE_LOCK_TOOLTIP))
                .color(coursecraft_render::palette(ui.ctx()).text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        );
    }
    ui.add_enabled_ui(!more.state_locked, |ui| {
        show_table_rows_columns_controls(
            ui,
            slide_id,
            object_id,
            table.columns.len(),
            rows.len(),
            resolved_cell,
            resolved_cell.map(|_| target_range(&table, resolved_cell)),
            actions,
        );
    });

    inspector_separator(ui);
    if let Some((row, column)) = resolved_cell
        && let Some(cell) = rows.get(row).and_then(|line| line.cells.get(column))
    {
        inspector_section_header(ui, "Cell");
        ui.add_enabled_ui(!more.state_locked, |ui| {
            inspector_row(ui, "Fill", |ui| {
                let (response, valid_color) =
                    show_color_field(ui, "", &mut props.table_cell_fill, "prop_table_cell_fill");
                props.color_rect = Some(response.rect);
                if is_committed(&response, ui) && valid_color {
                    // Like Table Tools Shading, the fill covers the whole
                    // selected range, not just its anchor cell.
                    let (range_row, range_column, range_rows, range_columns) =
                        target_range(&table, resolved_cell);
                    actions.push((
                        "table.format_cells",
                        serde_json::json!({
                            "slide": slide_id,
                            "object": object_id,
                            "row": range_row,
                            "column": range_column,
                            "rows": range_rows,
                            "columns": range_columns,
                            "fill": props.table_cell_fill.trim(),
                        }),
                    ));
                } else if !response.has_focus() {
                    // Not being typed in: follow the model, so an undo (or any
                    // other change) does not leave the old fill showing.
                    let model_fill = cell
                        .fill
                        .as_ref()
                        .map_or_else(|| "#FFFFFF".to_owned(), |fill| fill.0.clone());
                    if props.table_cell_fill != model_fill {
                        props.table_cell_fill = model_fill;
                    }
                }
            });
            // Text formatting covers every selected cell, as the fill does.
            let cells = if more.inline_cell.is_some() {
                vec![(row, column)]
            } else {
                crate::text_format::cells_in_range(
                    rows,
                    table.columns.len(),
                    target_range(&table, resolved_cell),
                )
            };
            let spread = |cmd: &str, params: &Json| spread_to_cells(rows, &cells, cmd, params);
            let requests_from = font_requests.len();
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
                    content_locked: obj.locked,
                    text_translation: cell_tr.clone(),
                    ..Default::default()
                },
                system_fonts,
                font_requests,
                &mut preview,
            ) {
                actions.extend(
                    spread(action.0, &action.1)
                        .into_iter()
                        .map(|params| (action.0, params)),
                );
            }
            if cells.len() > 1 {
                for request in font_requests.iter_mut().skip(requests_from) {
                    spread_font_request(request, spread);
                }
            }
            if let Some((wid, (cmd, params))) = preview {
                let cmds = spread(cmd, &params).into_iter().map(|p| (cmd, p)).collect();
                crate::drag_preview::submit_preview(ui.ctx(), wid, slide_id, cmds);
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
                actions.extend(
                    spread(action.0, &action.1)
                        .into_iter()
                        .map(|params| (action.0, params)),
                );
            }
            if let Some((wid, (cmd, params))) = para_preview {
                let cmds = spread(cmd, &params).into_iter().map(|p| (cmd, p)).collect();
                crate::drag_preview::submit_preview(ui.ctx(), wid, slide_id, cmds);
            }
        });
    } else {
        inspector_row(ui, "Cell", |ui| {
            ui.label(
                RichText::new(crate::tl!("Click a cell to edit its text and fill"))
                    .color(coursecraft_render::palette(ui.ctx()).text_secondary)
                    .size(coursecraft_render::SIZE_SMALL),
            );
        });
    }

    if more_link(more.panels, ui, Section::ObjectTable) {
        show_table_more(
            ui,
            props,
            &table,
            resolved_cell,
            more.pen,
            more.theme_accent,
            more.state_locked,
            actions,
        );
    }
}

/// The parameters of a text formatting command for every one of `cells`, when it was made for the
/// whole text of its own cell. A command on some words, the text itself or a link stays on its cell.
pub(crate) fn spread_to_cells(
    rows: &[TableRow],
    cells: &[(usize, usize)],
    cmd: &str,
    params: &Json,
) -> Vec<Json> {
    let text_of = |(row, column): (usize, usize)| {
        rows.get(row)
            .and_then(|line| line.cells.get(column))
            .map_or("", |cell| cell.text.as_str())
    };
    let index = |key: &str| {
        params
            .get(key)
            .and_then(Json::as_u64)
            .and_then(|n| usize::try_from(n).ok())
    };
    let own = index("row").zip(index("column"));
    let covers = |len: usize| match (index("start"), index("end")) {
        (Some(0), Some(end)) => end == 0 || end >= len,
        (None, None) => true,
        _ => false,
    };
    let whole = own.is_some_and(|own| match cmd {
        "text.style_range" => covers(text_of(own).chars().count()),
        "text.set_paragraphs" => covers(coursecraft_course::text::paragraph_count(text_of(own))),
        "text.set_paragraph" => true,
        _ => false,
    });
    if cells.len() < 2 || !whole {
        return vec![params.clone()];
    }
    cells
        .iter()
        .map(|&cell| {
            let mut params = params.clone();
            params["row"] = json!(cell.0);
            params["column"] = json!(cell.1);
            match cmd {
                // Zero to zero is the whole text.
                "text.style_range" => {
                    params["start"] = json!(0);
                    params["end"] = json!(0);
                }
                "text.set_paragraphs" => {
                    params["start"] = json!(0);
                    params["end"] = json!(coursecraft_course::text::paragraph_count(text_of(cell)));
                }
                _ => {}
            }
            params
        })
        .collect()
}

/// Apply a font still to be added to the course to every selected cell too.
fn spread_font_request(
    request: &mut crate::EditorRequest,
    spread: impl Fn(&str, &Json) -> Vec<Json>,
) {
    let spread_step = |(cmd, params): &(String, Json)| -> Vec<(String, Json)> {
        spread(cmd, params)
            .into_iter()
            .map(|params| (cmd.clone(), params))
            .collect()
    };
    match request {
        crate::EditorRequest::AddWeightedSystemFont { steps, .. } => {
            *steps = steps.iter().flat_map(spread_step).collect();
        }
        crate::EditorRequest::AddSystemFont {
            family,
            apply: Some(step),
        } => {
            let steps = spread_step(step);
            *request = crate::EditorRequest::AddWeightedSystemFont {
                family: std::mem::take(family),
                weight: 0,
                steps,
            };
        }
        _ => {}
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
    // The Edit-State Mode banner stands above the Common rows in
    // `show_table_controls`; the More… rows are simply disabled here.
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
/// `cell_range` is the selected range as (row, column, rows, columns): every
/// row or column it spans is inserted or deleted, as on the ribbon.
#[allow(clippy::too_many_arguments)]
pub(crate) fn show_table_rows_columns_controls(
    ui: &mut Ui,
    slide_id: &str,
    object_id: &str,
    columns_len: usize,
    rows_len: usize,
    selected_cell: Option<(usize, usize)>,
    cell_range: Option<(usize, usize, usize, usize)>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let has_cell = selected_cell.is_some();
    let select_cell_tip = crate::tl!("Select a table cell first");
    let (range_row, range_column, range_rows, range_columns) = cell_range.unwrap_or((0, 0, 1, 1));
    // One action per row or column, all at the same index, so the batch the
    // panel runs is a single undo step (as the ribbon does).
    let insert_row_count = range_rows.min(TABLE_MAX_AXIS.saturating_sub(rows_len).max(1));
    let insert_column_count = range_columns.min(TABLE_MAX_AXIS.saturating_sub(columns_len).max(1));
    let delete_row_count = range_rows.min(rows_len.saturating_sub(1));
    let delete_column_count = range_columns.min(columns_len.saturating_sub(1));

    inspector_separator(ui);
    inspector_section_header(ui, "Rows");
    inspector_row(ui, "Row", |ui| {
        if let Some((row, _)) = selected_cell {
            ui.label(craft_i18n::fmt(
                crate::tl!("{n} of {total}"),
                &[
                    ("n", &row.saturating_add(1).min(rows_len.max(1)).to_string()),
                    ("total", &rows_len.to_string()),
                ],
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
            && selected_cell.is_some()
        {
            for _ in 0..insert_row_count.max(1) {
                actions.push((
                    "table.insert_row",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "index": range_row.min(rows_len),
                    }),
                ));
            }
        }
        if ui
            .add_enabled(has_cell, egui::Button::new(crate::tl!("Insert below")))
            .on_disabled_hover_text(select_cell_tip)
            .clicked()
            && selected_cell.is_some()
        {
            let index = range_row.saturating_add(range_rows.max(1)).min(rows_len);
            for _ in 0..insert_row_count.max(1) {
                actions.push((
                    "table.insert_row",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "index": index,
                    }),
                ));
            }
        }
        let can_delete_row = has_cell && rows_len > 1 && range_rows < rows_len;
        let delete_row_tip = if !has_cell {
            select_cell_tip
        } else {
            crate::tl!("A table must have at least one row")
        };
        if ui
            .add_enabled(can_delete_row, egui::Button::new(crate::tl!("Delete row")))
            .on_disabled_hover_text(delete_row_tip)
            .clicked()
            && selected_cell.is_some()
        {
            for _ in 0..delete_row_count.max(1) {
                actions.push((
                    "table.delete_row",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "index": range_row.min(rows_len.saturating_sub(1)),
                    }),
                ));
            }
        }
    });

    inspector_separator(ui);
    inspector_section_header(ui, "Columns");
    inspector_row(ui, "Column", |ui| {
        if let Some((_, column)) = selected_cell {
            ui.label(craft_i18n::fmt(
                crate::tl!("{n} of {total}"),
                &[
                    (
                        "n",
                        &column.saturating_add(1).min(columns_len.max(1)).to_string(),
                    ),
                    ("total", &columns_len.to_string()),
                ],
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
            && selected_cell.is_some()
        {
            for _ in 0..insert_column_count.max(1) {
                actions.push((
                    "table.insert_column",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "index": range_column.min(columns_len),
                    }),
                ));
            }
        }
        if ui
            .add_enabled(has_cell, egui::Button::new(crate::tl!("Insert right")))
            .on_disabled_hover_text(select_cell_tip)
            .clicked()
            && selected_cell.is_some()
        {
            let index = range_column
                .saturating_add(range_columns.max(1))
                .min(columns_len);
            for _ in 0..insert_column_count.max(1) {
                actions.push((
                    "table.insert_column",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "index": index,
                    }),
                ));
            }
        }
        let can_delete_col = has_cell && columns_len > 1 && range_columns < columns_len;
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
            && selected_cell.is_some()
        {
            for _ in 0..delete_column_count.max(1) {
                actions.push((
                    "table.delete_column",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "index": range_column.min(columns_len.saturating_sub(1)),
                    }),
                ));
            }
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
        if crate::widgets::checkbox(ui, &mut props.table_outer_enabled, "").changed() {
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
        if crate::widgets::checkbox(ui, &mut props.table_inner_enabled, "").changed() {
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

/// Quick border buttons beside the border diagram: label and
/// `table.format_cells` `border` (`None` clears every edge).
const QUICK_BORDERS: [(&str, Option<&str>); 4] = [
    ("All", Some("all")),
    ("Outside", Some("outside")),
    ("Inside", Some("inside")),
    ("None", None),
];

/// Dash styles the pen offers, with their sentence-case labels.
const PEN_DASHES: [(DashStyle, &str); 4] = [
    (DashStyle::Solid, "Solid"),
    (DashStyle::Dash, "Dash"),
    (DashStyle::Dot, "Dot"),
    (DashStyle::DashDot, "Dash-dot"),
];

/// Side length of the clickable border diagram, in points.
const DIAGRAM_SIZE: f32 = 72.0;
/// Inset of the diagram's square inside its widget, leaving room to hit the rim.
const DIAGRAM_INSET: f32 = 9.0;
/// How far from an edge (in points) a click still picks it.
const DIAGRAM_HIT: f32 = 8.0;
/// Accessible name of the border diagram widget.
pub(crate) const DIAGRAM_LABEL: &str = "Border diagram";

pub(super) struct SelectedTable {
    slide_id: String,
    object_id: String,
    frame: Rect,
    columns: Vec<f32>,
    rows: Vec<TableRow>,
    borders: TableBorders,
    header_row: bool,
    plain_header: bool,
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
            plain_header,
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
            plain_header: *plain_header,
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
            "Plain header",
            "plain_header",
            table.is_some_and(|t| t.plain_header),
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
        inspector_row_literal(ui, label, |ui| {
            if crate::widgets::checkbox(ui, &mut value, "").changed()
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

/// The pen as a `table.format_cells` `line` (`TablePen::line`, dash included
/// when not solid) with its colour normalized to `#RRGGBB`.
fn pen_line(pen: &TablePen) -> Json {
    let color = normalize_hex(&pen.color).unwrap_or_else(|| "#000000".to_owned());
    let mut line = pen.line();
    if let Some(map) = line.as_object_mut() {
        map.insert("color".to_owned(), Json::String(color));
    }
    line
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

    // Vertical alignment is always set here, from the cell's own `valign`,
    // across the whole target range (one cell, or the selected range).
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
        // A range spanning more than one visible cell merges as the range
        // itself; a single (possibly merged) cell grows by one neighbour.
        let (rr, cc, rh, cw) = target_range(t, Some((r, c)));
        let range_visible = {
            let mut seen: Option<(usize, usize)> = None;
            let mut many = false;
            for gr in rr..rr.saturating_add(rh) {
                for gc in cc..cc.saturating_add(cw) {
                    let Some(owner) = owners
                        .get(gr)
                        .and_then(|line| line.get(gc))
                        .copied()
                        .flatten()
                    else {
                        continue;
                    };
                    match seen {
                        None => seen = Some(owner),
                        Some(first) if first != owner => many = true,
                        Some(_) => {}
                    }
                }
            }
            many
        };
        let (right_rect, down_rect, can_right, can_down) = if range_visible {
            let can = can_merge_range(&t.rows, &owners, rr, cc, rh, cw);
            ((rr, cc, rh, cw), (rr, cc, rh, cw), can, can)
        } else {
            (
                (or, oc, sr, sc.saturating_add(1)),
                (or, oc, sr.saturating_add(1), sc),
                oc.saturating_add(sc) < t.columns.len()
                    && can_merge_range(&t.rows, &owners, or, oc, sr, sc.saturating_add(1)),
                or.saturating_add(sr) < t.rows.len()
                    && can_merge_range(&t.rows, &owners, or, oc, sr.saturating_add(1), sc),
            )
        };
        Some((
            t, or, oc, sr, sc, can_split, can_right, can_down, right_rect, down_rect,
        ))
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
            && let Some((t, .., right_rect, _)) = merge_info
        {
            let (row, column, rows, columns) = right_rect;
            actions.push((
                "table.merge",
                json!({
                    "slide": t.slide_id,
                    "object": t.object_id,
                    "row": row,
                    "column": column,
                    "rows": rows,
                    "columns": columns,
                }),
            ));
        }
        if ui
            .add_enabled(can_down, egui::Button::new(crate::tl!("Merge down")))
            .on_disabled_hover_text(merge_tip)
            .clicked()
            && let Some((t, .., down_rect)) = merge_info
        {
            let (row, column, rows, columns) = down_rect;
            actions.push((
                "table.merge",
                json!({
                    "slide": t.slide_id,
                    "object": t.object_id,
                    "row": row,
                    "column": column,
                    "rows": rows,
                    "columns": columns,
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

/// One edge of the border diagram: a side of the selected cell, or for the
/// whole table also the lines between rows and between columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BorderEdge {
    Top,
    Right,
    Bottom,
    Left,
    InsideHorizontal,
    InsideVertical,
}

impl BorderEdge {
    /// Every edge, in the order of `CellBorders::sides` then the inside lines.
    const ALL: [Self; 6] = [
        Self::Top,
        Self::Right,
        Self::Bottom,
        Self::Left,
        Self::InsideHorizontal,
        Self::InsideVertical,
    ];

    /// The `table.format_cells` `border` value that draws exactly this edge.
    const fn border_set(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Right => "right",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::InsideHorizontal => "inside_horizontal",
            Self::InsideVertical => "inside_vertical",
        }
    }

    /// Sentence-case English name, looked up with `crate::tl!`.
    const fn label(self) -> &'static str {
        match self {
            Self::Top => "Top",
            Self::Right => "Right",
            Self::Bottom => "Bottom",
            Self::Left => "Left",
            Self::InsideHorizontal => "Inside horizontal",
            Self::InsideVertical => "Inside vertical",
        }
    }
}

/// Where the line drawn on a diagram edge comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineSource {
    /// The targeted cell (or a cell on the table's edge) stores it.
    Cell,
    /// The cell on the other side of the edge stores it.
    Neighbour,
    /// The table's outer border.
    TableOuter,
    /// The table's inner border.
    TableInner,
    /// The table style's edge, where no table border replaces it.
    TableStyle,
}

/// What the border diagram knows about one edge.
#[derive(Debug, Clone, PartialEq)]
struct EdgeState {
    edge: BorderEdge,
    /// The line the slide draws on this edge, and where it comes from.
    shown: Option<(Outline, LineSource)>,
    /// A targeted cell stores its own line here, so a click clears it.
    own: bool,
}

/// Whether an outline draws anything, as compose's `resolve_outline` decides.
fn drawable(outline: &Outline) -> bool {
    outline.width.is_finite()
        && outline.width > 0.0
        && outline.width <= 50.0
        && coursecraft_render::parse_color(&outline.color).is_some_and(|c| c.a() > 0)
}

/// The style's edges for a cell, as compose draws them: only where the
/// table sets no borders of its own (or hides the style's). The text colour
/// argument does not affect the edges.
fn styled_cell_edges(
    table: &SelectedTable,
    row: usize,
    column: usize,
    rows: usize,
    cols: usize,
) -> [Option<Outline>; 4] {
    if !table.borders.is_empty() {
        return [None, None, None, None];
    }
    let Some(style) = &table.style else {
        return [None, None, None, None];
    };
    let opts = TableStyleOptions {
        header_row: table.header_row,
        total_row: table.total_row,
        first_column: table.first_column,
        last_column: table.last_column,
        banded_rows: table.banded_rows,
        banded_columns: table.banded_columns,
    };
    cell_look(
        style,
        CellPlace::at(row, column, rows, cols, opts),
        &Color("#000000".into()),
    )
    .edges
    .map(|edge| edge.filter(drawable))
}

/// Whether the rectangle holds an inside horizontal or vertical edge: two
/// different visible cells stacked or side by side. One merged cell covering
/// the rectangle has neither, however tall or wide it spans.
fn range_inside_edges(
    owners: &[Vec<Option<(usize, usize)>>],
    r0: usize,
    c0: usize,
    rh: usize,
    cw: usize,
) -> (bool, bool) {
    let owner_at = |r: usize, c: usize| owners.get(r).and_then(|l| l.get(c)).copied().flatten();
    let (mut horizontal, mut vertical) = (false, false);
    for gr in r0..r0.saturating_add(rh) {
        for gc in c0..c0.saturating_add(cw) {
            let Some(owner) = owner_at(gr, gc) else {
                continue;
            };
            if gr.saturating_add(1) < r0.saturating_add(rh)
                && owner_at(gr.saturating_add(1), gc).is_some_and(|below| below != owner)
            {
                horizontal = true;
            }
            if gc.saturating_add(1) < c0.saturating_add(cw)
                && owner_at(gr, gc.saturating_add(1)).is_some_and(|right| right != owner)
            {
                vertical = true;
            }
        }
    }
    (horizontal, vertical)
}

/// Aggregate found lines into edge states, keeping the inside edges only
/// where the target holds more than one visible cell across that line.
fn aggregated_edge_states(
    table: &SelectedTable,
    found: &[Option<Outline>; 6],
    styled_found: &[Option<Outline>; 6],
    own: &[bool; 6],
    inside_h: bool,
    inside_v: bool,
) -> Vec<EdgeState> {
    BorderEdge::ALL
        .iter()
        .enumerate()
        .filter(|(index, _)| match index {
            4 => inside_h,
            5 => inside_v,
            _ => true,
        })
        .map(|(index, &edge)| EdgeState {
            edge,
            shown: found
                .get(index)
                .cloned()
                .flatten()
                .map(|o| (o, LineSource::Cell))
                .or_else(|| {
                    styled_found
                        .get(index)
                        .cloned()
                        .flatten()
                        .map(|o| (o, LineSource::TableStyle))
                })
                .or_else(|| {
                    let rim = index < 4;
                    let line = if rim {
                        &table.borders.outer
                    } else {
                        &table.borders.inner
                    };
                    line.clone().filter(drawable).map(|o| {
                        (
                            o,
                            if rim {
                                LineSource::TableOuter
                            } else {
                                LineSource::TableInner
                            },
                        )
                    })
                }),
            own: own.get(index).copied().unwrap_or(false),
        })
        .collect()
}

/// The edges of the selected cell, or of the whole table when no cell is
/// selected, with the line each one shows: the cell's own, else the
/// neighbouring cell's, else the table's outer or inner border, else the
/// table style's edge where the style still draws it.
fn border_edges(table: &SelectedTable, selected_cell: Option<(usize, usize)>) -> Vec<EdgeState> {
    let rows = table.rows.len();
    let cols = table.columns.len();
    let owners = table_cell_owners(&table.rows, cols);
    let owner_at = |r: usize, c: usize| owners.get(r).and_then(|l| l.get(c)).copied().flatten();
    let cell_at = |(r, c): (usize, usize)| table.rows.get(r).and_then(|l| l.cells.get(c));
    let table_line = |rim: bool| {
        if rim {
            table
                .borders
                .outer
                .clone()
                .filter(drawable)
                .map(|o| (o, LineSource::TableOuter))
        } else {
            table
                .borders
                .inner
                .clone()
                .filter(drawable)
                .map(|o| (o, LineSource::TableInner))
        }
    };
    let styled_edges = |r: usize, c: usize| styled_cell_edges(table, r, c, rows, cols);
    let inside_edges =
        |r0: usize, c0: usize, rh: usize, cw: usize| range_inside_edges(&owners, r0, c0, rh, cw);

    if let Some((r, c)) = selected_cell {
        // A multi-cell range also has inside edges between its rows and
        // columns; aggregate them over the cells of the range.
        let (rr, cc, rh, cw) = target_range(table, selected_cell);
        if rh > 1 || cw > 1 {
            let mut found: [Option<Outline>; 6] = [None, None, None, None, None, None];
            let mut styled_found: [Option<Outline>; 6] = [None, None, None, None, None, None];
            let mut own = [false; 6];
            for gr in rr..rr.saturating_add(rh) {
                for gc in cc..cc.saturating_add(cw) {
                    if owner_at(gr, gc) != Some((gr, gc)) {
                        continue;
                    }
                    let Some(cell) = cell_at((gr, gc)) else {
                        continue;
                    };
                    let bottom_row = gr.saturating_add(usize::from(cell.row_span.max(1)));
                    let right_col = gc.saturating_add(usize::from(cell.col_span.max(1)));
                    let sides = cell.borders.sides();
                    let indices = [
                        if gr == rr { 0 } else { 4 },
                        if right_col >= cc.saturating_add(cw) {
                            1
                        } else {
                            5
                        },
                        if bottom_row >= rr.saturating_add(rh) {
                            2
                        } else {
                            4
                        },
                        if gc == cc { 3 } else { 5 },
                    ];
                    for (side, line) in sides.into_iter().enumerate() {
                        let Some(line) = line else {
                            continue;
                        };
                        let Some(&index) = indices.get(side) else {
                            continue;
                        };
                        if let Some(slot) = own.get_mut(index) {
                            *slot = true;
                        }
                        if let Some(slot) = found.get_mut(index)
                            && slot.is_none()
                            && drawable(line)
                        {
                            *slot = Some(line.clone());
                        }
                    }
                    for (side, line) in styled_edges(gr, gc).into_iter().enumerate() {
                        let Some(line) = line else {
                            continue;
                        };
                        let Some(&index) = indices.get(side) else {
                            continue;
                        };
                        if let Some(slot) = styled_found.get_mut(index)
                            && slot.is_none()
                        {
                            *slot = Some(line);
                        }
                    }
                }
            }
            let (inside_h, inside_v) = inside_edges(rr, cc, rh, cw);
            return aggregated_edge_states(table, &found, &styled_found, &own, inside_h, inside_v);
        }
        let Some(cell) = cell_at((r, c)) else {
            return Vec::new();
        };
        let bottom_row = r.saturating_add(usize::from(cell.row_span.max(1)));
        let right_col = c.saturating_add(usize::from(cell.col_span.max(1)));
        let neighbours = [
            r.checked_sub(1).and_then(|above| owner_at(above, c)),
            (right_col < cols).then(|| owner_at(r, right_col)).flatten(),
            (bottom_row < rows)
                .then(|| owner_at(bottom_row, c))
                .flatten(),
            c.checked_sub(1).and_then(|left| owner_at(r, left)),
        ];
        let rim = [r == 0, right_col >= cols, bottom_row >= rows, c == 0];
        let sides = cell.borders.sides();
        return (0..4)
            .filter_map(|side| {
                let edge = *BorderEdge::ALL.get(side)?;
                let own = sides.get(side).copied().flatten();
                let opposite = (side + 2) % 4;
                let neighbour = neighbours
                    .get(side)
                    .copied()
                    .flatten()
                    .and_then(cell_at)
                    .and_then(|n| n.borders.sides().get(opposite).copied().flatten())
                    .filter(|o| drawable(o));
                let shown = own
                    .filter(|o| drawable(o))
                    .map(|o| (o.clone(), LineSource::Cell))
                    .or_else(|| neighbour.map(|o| (o.clone(), LineSource::Neighbour)))
                    .or_else(|| table_line(rim.get(side).copied().unwrap_or(true)))
                    .or_else(|| {
                        styled_edges(r, c)
                            .get(side)
                            .cloned()
                            .flatten()
                            .map(|o| (o, LineSource::TableStyle))
                    });
                Some(EdgeState {
                    edge,
                    shown,
                    own: own.is_some(),
                })
            })
            .collect();
    }

    // The whole table: rim sides, then the lines between rows and columns.
    let (found, styled_found, own) = whole_table_aggregates(table);
    let (inside_h, inside_v) = inside_edges(0, 0, rows, cols);
    aggregated_edge_states(table, &found, &styled_found, &own, inside_h, inside_v)
}

/// Every drawn line of the whole table, aggregated by diagram edge: the
/// cells' own lines, the style's, and which edges a cell stores itself.
fn whole_table_aggregates(
    table: &SelectedTable,
) -> ([Option<Outline>; 6], [Option<Outline>; 6], [bool; 6]) {
    let rows = table.rows.len();
    let cols = table.columns.len();
    let owners = table_cell_owners(&table.rows, cols);
    let owner_at = |r: usize, c: usize| owners.get(r).and_then(|l| l.get(c)).copied().flatten();
    let cell_at = |(r, c): (usize, usize)| table.rows.get(r).and_then(|l| l.cells.get(c));
    let mut found: [Option<Outline>; 6] = [None, None, None, None, None, None];
    let mut styled_found: [Option<Outline>; 6] = [None, None, None, None, None, None];
    let mut own = [false; 6];
    for r in 0..rows {
        for c in 0..cols {
            if owner_at(r, c) != Some((r, c)) {
                continue;
            }
            let Some(cell) = cell_at((r, c)) else {
                continue;
            };
            let bottom_row = r.saturating_add(usize::from(cell.row_span.max(1)));
            let right_col = c.saturating_add(usize::from(cell.col_span.max(1)));
            let rim = [r == 0, right_col >= cols, bottom_row >= rows, c == 0];
            for (side, line) in cell.borders.sides().into_iter().enumerate() {
                let Some(line) = line else {
                    continue;
                };
                let index = if rim.get(side).copied().unwrap_or(true) {
                    side
                } else if side % 2 == 0 {
                    4
                } else {
                    5
                };
                if let Some(slot) = own.get_mut(index) {
                    *slot = true;
                }
                if let Some(slot) = found.get_mut(index)
                    && slot.is_none()
                    && drawable(line)
                {
                    *slot = Some(line.clone());
                }
            }
            for (side, line) in styled_cell_edges(table, r, c, rows, cols)
                .into_iter()
                .enumerate()
            {
                let Some(line) = line else {
                    continue;
                };
                let index = if rim.get(side).copied().unwrap_or(true) {
                    side
                } else if side % 2 == 0 {
                    4
                } else {
                    5
                };
                if let Some(slot) = styled_found.get_mut(index)
                    && slot.is_none()
                {
                    *slot = Some(line);
                }
            }
        }
    }
    (found, styled_found, own)
}

/// The two ends of an edge inside the diagram's square.
fn edge_segment(square: ScreenRect, edge: BorderEdge) -> [Pos2; 2] {
    let mid = square.center();
    match edge {
        BorderEdge::Top => [square.left_top(), square.right_top()],
        BorderEdge::Right => [square.right_top(), square.right_bottom()],
        BorderEdge::Bottom => [square.left_bottom(), square.right_bottom()],
        BorderEdge::Left => [square.left_top(), square.left_bottom()],
        BorderEdge::InsideHorizontal => [pos2(square.left(), mid.y), pos2(square.right(), mid.y)],
        BorderEdge::InsideVertical => [pos2(mid.x, square.top()), pos2(mid.x, square.bottom())],
    }
}

fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if !len_sq.is_finite() || len_sq <= f32::EPSILON {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// The edge under `pointer`, if one lies within the hit distance.
fn hit_edge(square: ScreenRect, edges: &[EdgeState], pointer: Pos2) -> Option<BorderEdge> {
    edges
        .iter()
        .map(|state| {
            let [a, b] = edge_segment(square, state.edge);
            (state.edge, distance_to_segment(pointer, a, b))
        })
        .filter(|(_, d)| d.is_finite() && *d <= DIAGRAM_HIT)
        .min_by(|x, y| x.1.total_cmp(&y.1))
        .map(|(edge, _)| edge)
}

/// The dash lengths of an outline, in multiples of its width (empty: solid).
fn dash_pattern(outline: &Outline) -> Vec<f32> {
    match &outline.dash_pattern {
        Some(pattern)
            if !pattern.is_empty() && pattern.iter().all(|v| v.is_finite() && *v > 0.0) =>
        {
            pattern.clone()
        }
        _ => outline.dash.default_pattern().to_vec(),
    }
}

/// Stroke `a`–`b`, broken by `pattern` (multiples of `unit`; empty is solid).
fn paint_dashed_segment(
    painter: &Painter,
    a: Pos2,
    b: Pos2,
    stroke: Stroke,
    pattern: &[f32],
    unit: f32,
) {
    let len = a.distance(b);
    if pattern.is_empty() || !len.is_finite() || len <= 0.0 {
        painter.line_segment([a, b], stroke);
        return;
    }
    let dir = (b - a) / len;
    let mut at = 0.0_f32;
    for (i, part) in pattern.iter().cycle().enumerate().take(1024) {
        if at >= len {
            break;
        }
        let step = (part * unit).max(0.5);
        if i % 2 == 0 {
            let end = (at + step).min(len);
            painter.line_segment([a + dir * at, a + dir * end], stroke);
        }
        at += step;
    }
}

/// Paint one stored line along `a`–`b` with its colour, width and dash.
fn paint_outline_segment(painter: &Painter, a: Pos2, b: Pos2, outline: &Outline) {
    let color = coursecraft_render::parse_color(&outline.color).unwrap_or(Color32::BLACK);
    let width = if outline.width.is_finite() {
        outline.width.clamp(1.0, 4.0)
    } else {
        1.0
    };
    paint_dashed_segment(
        painter,
        a,
        b,
        Stroke::new(width, color),
        &dash_pattern(outline),
        width.max(2.0),
    );
}

/// The faint dashed guide drawn where an edge has no line.
fn paint_guide_segment(painter: &Painter, a: Pos2, b: Pos2, color: Color32) {
    paint_dashed_segment(
        painter,
        a,
        b,
        Stroke::new(1.0, color.gamma_multiply(0.45)),
        &[2.0, 2.0],
        1.5,
    );
}

/// Lowercase dash name for the edge tooltip.
fn dash_name(dash: DashStyle) -> &'static str {
    match dash {
        DashStyle::Solid => crate::tl!("solid"),
        DashStyle::Dash => crate::tl!("dash"),
        DashStyle::Dot => crate::tl!("dot"),
        DashStyle::DashDot => crate::tl!("dash-dot"),
        DashStyle::Custom => crate::tl!("custom"),
    }
}

/// "Top: 1 px #000000, solid" or "Top: none", plus where the line comes from.
fn edge_description(state: &EdgeState) -> String {
    let edge = crate::tl!(state.edge.label());
    let Some((line, source)) = &state.shown else {
        return craft_i18n::fmt(crate::tl!("{edge}: none"), &[("edge", edge)]);
    };
    let color = normalize_hex(&line.color.0).unwrap_or_else(|| line.color.0.clone());
    let width = format!("{}", (line.width * 100.0).round() / 100.0);
    let mut text = craft_i18n::fmt(
        crate::tl!("{edge}: {width} px {color}, {dash}"),
        &[
            ("edge", edge),
            ("width", &width),
            ("color", &color),
            ("dash", dash_name(line.dash)),
        ],
    );
    let from = match source {
        LineSource::Cell => None,
        LineSource::Neighbour => Some(crate::tl!("from the neighbouring cell")),
        LineSource::TableOuter => Some(crate::tl!("from the table's outer border")),
        LineSource::TableInner => Some(crate::tl!("from the table's inner border")),
        LineSource::TableStyle => Some(crate::tl!("from the table style")),
    };
    if let Some(from) = from {
        text.push_str(" (");
        text.push_str(from);
        text.push(')');
    }
    text
}

/// One `table.format_cells` over the target range drawing `border` with `line`.
fn format_borders(
    table: &SelectedTable,
    selected_cell: Option<(usize, usize)>,
    border: &str,
    line: Json,
) -> (&'static str, Json) {
    let (row, column, rows, columns) = target_range(table, selected_cell);
    (
        "table.format_cells",
        json!({
            "slide": table.slide_id,
            "object": table.object_id,
            "row": row,
            "column": column,
            "rows": rows,
            "columns": columns,
            "border": border,
            "line": line,
        }),
    )
}

/// The clickable cell border diagram. A click toggles the edge under the
/// pointer: a stored line is cleared, a missing one gets the pen.
fn show_border_diagram(
    ui: &mut Ui,
    table: Option<&SelectedTable>,
    selected_cell: Option<(usize, usize)>,
    pen: Json,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let (rect, response) = ui.allocate_exact_size(vec2(DIAGRAM_SIZE, DIAGRAM_SIZE), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let enabled = ui.is_enabled() && table.is_some();
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, enabled, crate::tl!(DIAGRAM_LABEL))
    });
    let palette = coursecraft_render::palette(ui.ctx());
    let square = rect.shrink(DIAGRAM_INSET);
    let whole_table = selected_cell.is_none();
    let edges = match table {
        Some(t) => border_edges(t, selected_cell),
        None => BorderEdge::ALL
            .iter()
            .filter(|e| {
                whole_table
                    || !matches!(e, BorderEdge::InsideHorizontal | BorderEdge::InsideVertical)
            })
            .map(|&edge| EdgeState {
                edge,
                shown: None,
                own: false,
            })
            .collect(),
    };
    let hovered = if enabled {
        response
            .hover_pos()
            .and_then(|p| hit_edge(square, &edges, p))
    } else {
        None
    };

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, palette.input);
    painter.rect_filled(square, 0.0, palette.panel);
    if let Some(edge) = hovered {
        let [a, b] = edge_segment(square, edge);
        painter.line_segment(
            [a, b],
            Stroke::new(7.0, palette.accent.gamma_multiply(0.35)),
        );
    }
    for state in &edges {
        let [a, b] = edge_segment(square, state.edge);
        match &state.shown {
            Some((line, _)) => paint_outline_segment(&painter, a, b, line),
            None => paint_guide_segment(&painter, a, b, palette.text_secondary),
        }
    }

    let Some(edge) = hovered else {
        return;
    };
    let Some(state) = edges.iter().find(|s| s.edge == edge) else {
        return;
    };
    let hint = if state.own {
        crate::tl!("Click to remove this line")
    } else {
        crate::tl!("Click to draw this edge with the pen")
    };
    let tip = format!("{}\n{hint}", edge_description(state));
    let clicked = response.clicked();
    response.on_hover_text(tip);
    if clicked && let Some(t) = table {
        let line = if state.own { Json::Null } else { pen };
        actions.push(format_borders(t, selected_cell, edge.border_set(), line));
    }
}

/// A quick border button: a painted icon over its label.
fn quick_border_button(ui: &mut Ui, label: &str, border: Option<&str>) -> egui::Response {
    let text = crate::tl!(label);
    let (rect, response) = ui.allocate_exact_size(vec2(56.0, 34.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    let visuals = ui.style().interact(&response);
    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        visuals.corner_radius,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let icon =
        ScreenRect::from_center_size(pos2(rect.left() + 13.0, rect.center().y), vec2(14.0, 14.0));
    crate::table_border_icons::paint_border_icon(
        &painter,
        icon,
        border.unwrap_or("none"),
        visuals.text_color(),
        visuals.text_color().gamma_multiply(0.45),
    );
    painter.text(
        pos2(rect.left() + 25.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        egui::FontId::proportional(coursecraft_render::SIZE_SMALL),
        visuals.text_color(),
    );
    response
}

/// The pen's dash picker: a combo whose rows show a sample of each style.
fn show_pen_dash(ui: &mut Ui, dash: &mut DashStyle) {
    let current = PEN_DASHES
        .iter()
        .find(|(d, _)| d == dash)
        .map_or("Solid", |(_, label)| label);
    ui.horizontal(|ui| {
        crate::widgets::styled_combo(ui, "table_panel_pen_dash", 90.0)
            .selected_text(crate::tl!(current))
            .show_ui(ui, |ui| {
                for (choice, label) in PEN_DASHES {
                    let text = crate::tl!(label);
                    let selected = *dash == choice;
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(130.0, 24.0), Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::RadioButton,
                            ui.is_enabled(),
                            selected,
                            text,
                        )
                    });
                    let visuals = ui.style().interact_selectable(&response, selected);
                    let painter = ui.painter_at(rect);
                    if selected || response.hovered() {
                        painter.rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
                    }
                    let sample = ScreenRect::from_min_size(
                        pos2(rect.left() + 6.0, rect.top()),
                        vec2(44.0, rect.height()),
                    );
                    crate::table_border_icons::paint_pen_line(
                        &painter,
                        sample,
                        2.0,
                        choice,
                        visuals.text_color(),
                    );
                    painter.text(
                        pos2(rect.left() + 58.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        text,
                        egui::FontId::proportional(coursecraft_render::SIZE_SMALL),
                        visuals.text_color(),
                    );
                    if response.clicked() {
                        *dash = choice;
                        ui.close();
                    }
                }
            });
        let (sample, _) = ui.allocate_exact_size(vec2(36.0, 16.0), Sense::hover());
        crate::table_border_icons::paint_pen_line(
            ui.painter(),
            sample,
            2.0,
            *dash,
            ui.visuals().widgets.inactive.text_color(),
        );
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
    inspector_row(ui, "Pen dash", |ui| {
        show_pen_dash(ui, &mut pen.dash);
    });

    ui.add_space(4.0);
    ui.label(
        RichText::new(if selected_cell.is_some() {
            crate::tl!("Selected cell: click an edge to add or remove it")
        } else {
            crate::tl!("Whole table: click an edge to add or remove it")
        })
        .color(coursecraft_render::palette(ui.ctx()).text_secondary)
        .size(coursecraft_render::SIZE_SMALL),
    );
    let pen = pen_line(pen);
    ui.horizontal(|ui| {
        show_border_diagram(ui, table, selected_cell, pen.clone(), actions);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            for pair in QUICK_BORDERS.chunks(2) {
                ui.horizontal(|ui| {
                    for &(label, border) in pair {
                        if quick_border_button(ui, label, border).clicked()
                            && let Some(t) = table
                        {
                            let action = match border {
                                Some(set) => format_borders(t, selected_cell, set, pen.clone()),
                                None => format_borders(t, selected_cell, "all", Json::Null),
                            };
                            actions.push(action);
                        }
                    }
                });
            }
        });
    });

    // The diagram is a mouse surface; these buttons give keyboard users
    // (Tab, then Space or Enter) the same one-edge toggles.
    if let Some(t) = table {
        let edges = border_edges(t, selected_cell);
        ui.horizontal_wrapped(|ui| {
            for state in &edges {
                if ui.button(crate::tl!(state.edge.label())).clicked() {
                    let line = if state.own { Json::Null } else { pen.clone() };
                    actions.push(format_borders(
                        t,
                        selected_cell,
                        state.edge.border_set(),
                        line,
                    ));
                }
            }
        });
    }

    inspector_separator(ui);
    if let Some(t) = table {
        show_table_outer_inner_borders(ui, props, &t.slide_id, &t.object_id, &t.borders, actions);
    } else {
        let mut dummy = PropertiesState::default();
        let empty = TableBorders::default();
        show_table_outer_inner_borders(ui, &mut dummy, "", "", &empty, actions);
    }
}

// ---------------------------------------------------------------------------
// Properties › Object › Chart
// ---------------------------------------------------------------------------

fn chart_kind_label(kind: coursecraft_course::ChartKind) -> &'static str {
    use coursecraft_course::ChartKind;
    match kind {
        ChartKind::Column => crate::tl!("Column chart"),
        ChartKind::ColumnStacked => crate::tl!("Stacked column chart"),
        ChartKind::Bar => crate::tl!("Bar chart"),
        ChartKind::BarStacked => crate::tl!("Stacked bar chart"),
        ChartKind::Line => crate::tl!("Line chart"),
        ChartKind::Pie => crate::tl!("Pie chart"),
        ChartKind::Doughnut => crate::tl!("Doughnut chart"),
    }
}

fn chart_legend_label(pos: coursecraft_course::ChartLegendPosition) -> &'static str {
    use coursecraft_course::ChartLegendPosition;
    match pos {
        ChartLegendPosition::Bottom => crate::tl!("Bottom"),
        ChartLegendPosition::Top => crate::tl!("Top"),
        ChartLegendPosition::Left => crate::tl!("Left"),
        ChartLegendPosition::Right => crate::tl!("Right"),
        ChartLegendPosition::None => crate::tl!("None"),
    }
}

fn chart_format_label(fmt: coursecraft_course::ChartNumberFormat) -> &'static str {
    use coursecraft_course::ChartNumberFormat;
    match fmt {
        ChartNumberFormat::Auto => crate::tl!("Auto"),
        ChartNumberFormat::Integer => crate::tl!("Integer"),
        ChartNumberFormat::Decimal => crate::tl!("Decimal"),
        ChartNumberFormat::Percent => crate::tl!("Percent"),
    }
}

fn chart_slice_labels_label(labels: coursecraft_course::ChartSliceLabels) -> &'static str {
    use coursecraft_course::ChartSliceLabels;
    match labels {
        ChartSliceLabels::None => crate::tl!("None"),
        ChartSliceLabels::Value => crate::tl!("Value"),
        ChartSliceLabels::Percent => crate::tl!("Percent"),
        ChartSliceLabels::ValuePercent => crate::tl!("Value and percent"),
    }
}

/// What the author is typing in the Chart section, and the chart it belongs to.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ChartPropDrafts {
    slide: String,
    object: String,
    /// The chart these buffers were last drawn for. Buffers of an older one are stale.
    model: Option<ObjectKind>,
    title: String,
    cat_axis: String,
    val_axis: String,
    prefix: String,
    suffix: String,
    min: String,
    max: String,
    text_size: String,
    series_colors: Vec<String>,
    point_colors: Vec<String>,
    text_color: String,
    background: String,
    /// Whether Min and Max are written with a decimal comma, as the slides are.
    decimal_comma: bool,
}

impl ChartPropDrafts {
    /// The command for what the author typed but did not commit yet, such as a title when
    /// the course is saved with the caret still in the field.
    pub(super) fn pending(
        &self,
        slide: &str,
        object: &Object,
        lang: Option<crate::languages::PropertyLanguage<'_>>,
        actions: &mut Vec<(&'static str, Json)>,
    ) {
        let ObjectKind::Chart {
            chart_kind,
            title,
            category_axis_title,
            value_axis_title,
            prefix,
            suffix,
            min,
            max,
            text_size,
            ..
        } = &object.kind
        else {
            return;
        };
        if self.slide != slide
            || self.object != object.id
            || object.locked
            || self.model.as_ref() != Some(&object.kind)
        {
            return;
        }
        let mut patch = serde_json::Map::new();
        let mut text = |key: &str, draft: &str, model: &Option<String>| {
            if lang.is_some_and(|l| {
                crate::languages::PropertyLanguage::flush_field(
                    l.object(slide, &object.id, key),
                    draft,
                    actions,
                )
            }) {
                return;
            }
            if draft != model.as_deref().unwrap_or_default() {
                let value = (!draft.is_empty()).then_some(draft);
                patch.insert(key.to_owned(), json!(value));
            }
        };
        text("title", self.title.trim(), title);
        text("prefix", &self.prefix, prefix);
        text("suffix", &self.suffix, suffix);
        if !chart_kind.is_pie_like() {
            text(
                "category_axis_title",
                self.cat_axis.trim(),
                category_axis_title,
            );
            text("value_axis_title", self.val_axis.trim(), value_axis_title);
            if let (Ok(low), Ok(high)) = (
                parse_opt_f64(&self.min, self.decimal_comma),
                parse_opt_f64(&self.max, self.decimal_comma),
            ) && !matches!((low, high), (Some(low), Some(high)) if low >= high)
            {
                if low != *min {
                    patch.insert("min".to_owned(), json!(low));
                }
                if high != *max {
                    patch.insert("max".to_owned(), json!(high));
                }
            }
        }
        if let Ok(size) = parse_text_size(&self.text_size)
            && size != *text_size
        {
            patch.insert("text_size".to_owned(), json!(size));
        }
        if !patch.is_empty() {
            patch.insert("slide".to_owned(), json!(slide));
            patch.insert("object".to_owned(), json!(object.id));
            actions.push(("chart.set_options", Json::Object(patch)));
        }
    }
}

/// The text size typed in the field: empty for the automatic one.
fn parse_text_size(raw: &str) -> Result<Option<f32>, ()> {
    if raw.trim().is_empty() {
        return Ok(None);
    }
    match raw.trim().parse::<f32>() {
        Ok(v) if v.is_finite() && v > 0.0 && v <= coursecraft_course::MAX_TEXT_SIZE => Ok(Some(v)),
        _ => Err(()),
    }
}

fn format_opt_f64(v: Option<f64>, decimal_comma: bool) -> String {
    v.filter(|n| n.is_finite())
        .map(|n| crate::chart_data::write_cell(n, decimal_comma))
        .unwrap_or_default()
}

fn parse_opt_f64(raw: &str, decimal_comma: bool) -> Result<Option<f64>, ()> {
    coursecraft_course::parse_chart_cell(raw, decimal_comma).map_err(|_| ())
}

fn format_opt_f32(v: Option<f32>) -> String {
    v.filter(|n| n.is_finite())
        .map(crate::chart_data::format_chart_f32)
        .unwrap_or_default()
}

/// The colour of one series or slice, with the switch that leaves it to the theme.
/// Returns the answer of the colour field and whether the switch was clicked.
fn show_chart_color_row(
    ui: &mut Ui,
    label: &str,
    hex: &mut String,
    salt: &'static str,
    automatic: bool,
) -> ((egui::Response, bool), bool) {
    inspector_row_literal(ui, label, |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let name = crate::tl!("Automatic colour");
            let toggle = ui
                .selectable_label(automatic, crate::tl!("Auto"))
                .on_hover_text(crate::tl!(
                    "The colour comes from the theme, stands out from the background and differs from the others"
                ));
            crate::chart_data::name_field(ui, &toggle, format!("{label}, {name}"));
            let field = ui
                .with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    show_color_field(ui, "", hex, salt)
                })
                .inner;
            (field, toggle.clicked())
        })
        .inner
    })
}

/// The Properties › Object › Chart section's rows.
///
/// Returns `true` when the author clicks "Edit data…" to open the Chart Data Grid modal.
#[allow(clippy::too_many_arguments)]
pub(super) fn show_chart_controls(
    ui: &mut Ui,
    drafts: &mut ChartPropDrafts,
    course: &coursecraft_course::Course,
    slide: &coursecraft_course::Slide,
    obj: &Object,
    font_families: &[String],
    state_locked: bool,
    lang: Option<crate::languages::PropertyLanguage<'_>>,
    actions: &mut Vec<(&'static str, Json)>,
) -> bool {
    use coursecraft_course::{
        CHART_MAX_AFFIX_CHARS, ChartKind, ChartLegendPosition, ChartNumberFormat, ChartSliceLabels,
    };
    let (theme, slide_id) = (&course.theme, slide.id.as_str());

    let ObjectKind::Chart {
        chart_kind,
        title,
        categories,
        series,
        legend,
        category_axis_title,
        value_axis_title,
        show_values,
        slice_labels,
        patterns,
        number_format,
        prefix,
        suffix,
        min,
        max,
        font,
        text_size,
        bold,
        italic,
        text_color,
        background,
    } = &obj.kind
    else {
        return false;
    };

    let object_id = obj.id.as_str();
    if drafts.slide != slide_id || drafts.object != object_id {
        *drafts = ChartPropDrafts {
            slide: slide_id.to_owned(),
            object: object_id.to_owned(),
            ..ChartPropDrafts::default()
        };
    }
    if drafts.model.as_ref() != Some(&obj.kind) {
        drafts.model = Some(obj.kind.clone());
    }
    let decimal_comma = super::decimal_comma(course);
    drafts.decimal_comma = decimal_comma;

    let title_tr = lang.and_then(|l| l.object(slide_id, object_id, "title"));
    let cat_axis_tr = lang.and_then(|l| l.object(slide_id, object_id, "category_axis_title"));
    let val_axis_tr = lang.and_then(|l| l.object(slide_id, object_id, "value_axis_title"));
    let prefix_tr = lang.and_then(|l| l.object(slide_id, object_id, "prefix"));
    let suffix_tr = lang.and_then(|l| l.object(slide_id, object_id, "suffix"));

    let shown_for =
        |tr: &Option<crate::languages::PropertyTranslation>, main: &Option<String>| match tr {
            Some(crate::languages::PropertyTranslation::Unit { value, .. }) => value.clone(),
            Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => String::new(),
            None => main.clone().unwrap_or_default(),
        };
    let model_title = shown_for(&title_tr, title);
    let model_cat_axis = shown_for(&cat_axis_tr, category_axis_title);
    let model_val_axis = shown_for(&val_axis_tr, value_axis_title);
    let model_prefix = shown_for(&prefix_tr, prefix);
    let model_suffix = shown_for(&suffix_tr, suffix);
    let model_min = format_opt_f64(*min, decimal_comma);
    let model_max = format_opt_f64(*max, decimal_comma);
    let model_size = format_opt_f32(*text_size);
    let model_text_color = text_color
        .as_ref()
        .map_or_else(|| theme.text.0.clone(), |c| c.0.clone());
    let model_bg_color = background
        .as_ref()
        .map_or_else(String::new, |c| c.0.clone());

    let sync_if_unfocused = |buf: &mut String, model: &str, id: egui::Id| {
        if ui.ctx().memory(|m| m.has_focus(id)) {
            return;
        }
        if buf != model {
            *buf = model.to_owned();
        }
    };

    let id_title = egui::Id::unique(("chart_title_field", slide_id, object_id));
    let id_cat_axis = egui::Id::unique(("chart_cat_axis_field", slide_id, object_id));
    let id_val_axis = egui::Id::unique(("chart_val_axis_field", slide_id, object_id));
    let id_prefix = egui::Id::unique(("chart_prefix_field", slide_id, object_id));
    let id_suffix = egui::Id::unique(("chart_suffix_field", slide_id, object_id));
    let id_min = egui::Id::unique(("chart_min_field", slide_id, object_id));
    let id_max = egui::Id::unique(("chart_max_field", slide_id, object_id));
    let id_size = egui::Id::unique(("chart_size_field", slide_id, object_id));

    sync_if_unfocused(&mut drafts.title, &model_title, id_title);
    sync_if_unfocused(&mut drafts.cat_axis, &model_cat_axis, id_cat_axis);
    sync_if_unfocused(&mut drafts.val_axis, &model_val_axis, id_val_axis);
    sync_if_unfocused(&mut drafts.prefix, &model_prefix, id_prefix);
    sync_if_unfocused(&mut drafts.suffix, &model_suffix, id_suffix);
    sync_if_unfocused(&mut drafts.min, &model_min, id_min);
    sync_if_unfocused(&mut drafts.max, &model_max, id_max);
    sync_if_unfocused(&mut drafts.text_size, &model_size, id_size);

    // What the canvas shows, for automatic colours too.
    let drawn: Vec<String> = coursecraft_render::chart_drawn_colors(course, slide, &obj.kind)
        .into_iter()
        .map(|color| color.0)
        .collect();
    let model_series_colors = if chart_kind.is_pie_like() {
        Vec::new()
    } else {
        drawn.clone()
    };
    if drafts.series_colors.len() != model_series_colors.len() {
        drafts.series_colors = model_series_colors.clone();
    }

    let first_pts = series.first().map(|s| &s.point_colors);
    let model_point_colors = if chart_kind.is_pie_like() {
        drawn
    } else {
        Vec::new()
    };
    let automatic_slice = |index: usize| match first_pts.and_then(|pts| pts.get(index)) {
        Some(own) => own.is_none(),
        None => series.first().is_none_or(|first| first.color.is_none()),
    };
    if drafts.point_colors.len() != model_point_colors.len() {
        drafts.point_colors = model_point_colors.clone();
    }

    if drafts.text_color.is_empty() {
        drafts.text_color = model_text_color.clone();
    }

    let edit_blocked = state_locked || obj.locked;
    let blocked_reason = if state_locked {
        crate::tl!(crate::STATE_LOCK_TOOLTIP)
    } else {
        crate::tl!("Unlock the object first")
    };
    if edit_blocked {
        ui.label(
            RichText::new(blocked_reason)
                .color(coursecraft_render::palette(ui.ctx()).text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        );
    }

    let mut open_grid = false;
    let p = coursecraft_render::palette(ui.ctx());

    ui.add_enabled_ui(!edit_blocked, |ui| {
        // Chart type combo
        inspector_row(ui, "Chart type", |ui| {
            egui::ComboBox::from_id_salt(("chart_kind_combo", object_id))
                .width(ui.available_width().max(80.0))
                .selected_text(chart_kind_label(*chart_kind))
                .show_ui(ui, |ui| {
                    for kind in [
                        ChartKind::Column,
                        ChartKind::ColumnStacked,
                        ChartKind::Bar,
                        ChartKind::BarStacked,
                        ChartKind::Line,
                        ChartKind::Pie,
                        ChartKind::Doughnut,
                    ] {
                        if ui
                            .selectable_label(*chart_kind == kind, chart_kind_label(kind))
                            .clicked()
                            && *chart_kind != kind
                        {
                            actions.push((
                                "chart.set_options",
                                json!({
                                    "slide": slide_id,
                                    "object": object_id,
                                    "chart_kind": kind,
                                }),
                            ));
                        }
                    }
                });
        });

        // Edit data button
        inspector_row(ui, "", |ui| {
            if ui.button(crate::tl!("Edit data…")).clicked() {
                open_grid = true;
            }
        });

        // Title
        inspector_row(ui, "Title", |ui| match &title_tr {
            Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
                crate::languages::show_needs_main_language_notice(ui);
            }
            Some(
                tr @ crate::languages::PropertyTranslation::Unit {
                    language,
                    unit_id,
                    value,
                    source,
                },
            ) => {
                let mut edit = egui::TextEdit::singleline(&mut drafts.title)
                    .align(crate::i18n::start_align2(egui::Align::Center))
                    .id(id_title)
                    .desired_width(f32::INFINITY);
                if let Some(hint) = tr.hint() {
                    edit = edit.hint_text(hint);
                }
                let r = crate::widgets::text_field_sized(
                    ui,
                    vec2(
                        ui.available_width().max(40.0),
                        coursecraft_render::CONTROL_COMPACT,
                    ),
                    edit,
                );
                if is_committed(&r, ui) && drafts.title != *value {
                    actions.push(crate::languages::set_property_translation_action(
                        language,
                        unit_id,
                        source,
                        &drafts.title,
                    ));
                }
            }
            None => {
                let r = crate::widgets::text_field_sized(
                    ui,
                    vec2(
                        ui.available_width().max(40.0),
                        coursecraft_render::CONTROL_COMPACT,
                    ),
                    egui::TextEdit::singleline(&mut drafts.title)
                        .align(crate::i18n::start_align2(egui::Align::Center))
                        .id(id_title)
                        .hint_text(crate::widgets::hint_text(ui, crate::tl!("No title")))
                        .desired_width(f32::INFINITY),
                );
                if is_committed(&r, ui) && drafts.title != model_title {
                    let next = if drafts.title.trim().is_empty() {
                        Json::Null
                    } else {
                        json!(drafts.title.trim())
                    };
                    actions.push((
                        "chart.set_options",
                        json!({ "slide": slide_id, "object": object_id, "title": next }),
                    ));
                }
            }
        });

        // Legend position
        inspector_row(ui, "Legend", |ui| {
            egui::ComboBox::from_id_salt(("chart_legend_combo", object_id))
                .width(ui.available_width().max(80.0))
                .selected_text(chart_legend_label(*legend))
                .show_ui(ui, |ui| {
                    for pos in [
                        ChartLegendPosition::Bottom,
                        ChartLegendPosition::Top,
                        ChartLegendPosition::Left,
                        ChartLegendPosition::Right,
                        ChartLegendPosition::None,
                    ] {
                        if ui
                            .selectable_label(*legend == pos, chart_legend_label(pos))
                            .clicked()
                            && *legend != pos
                        {
                            actions.push((
                                "chart.set_options",
                                json!({
                                    "slide": slide_id,
                                    "object": object_id,
                                    "legend": pos,
                                }),
                            ));
                        }
                    }
                });
        });

        // Value labels & Patterns
        inspector_row(ui, "Value labels", |ui| {
            // A pie can say its shares too, so one choice holds what other charts have
            // as a switch.
            if chart_kind.is_pie_like() {
                let now = ChartSliceLabels::of(*slice_labels, *show_values);
                egui::ComboBox::from_id_salt(("chart_slice_labels_combo", object_id))
                    .width(ui.available_width().max(80.0))
                    .selected_text(chart_slice_labels_label(now))
                    .show_ui(ui, |ui| {
                        for labels in [
                            ChartSliceLabels::None,
                            ChartSliceLabels::Value,
                            ChartSliceLabels::Percent,
                            ChartSliceLabels::ValuePercent,
                        ] {
                            if ui
                                .selectable_label(now == labels, chart_slice_labels_label(labels))
                                .clicked()
                                && now != labels
                            {
                                actions.push((
                                    "chart.set_options",
                                    json!({
                                        "slide": slide_id,
                                        "object": object_id,
                                        "slice_labels": labels,
                                    }),
                                ));
                            }
                        }
                    });
                return;
            }
            let mut show = *show_values;
            if crate::widgets::checkbox(ui, &mut show, "").changed() {
                actions.push((
                    "chart.set_options",
                    json!({
                        "slide": slide_id,
                        "object": object_id,
                        "show_values": show,
                    }),
                ));
            }
        });
        inspector_row(ui, "Patterns", |ui| {
            let mut pat = *patterns;
            if crate::widgets::checkbox(ui, &mut pat, "")
                .on_hover_text(crate::tl!("Helps people who cannot tell the colours apart"))
                .changed()
            {
                actions.push((
                    "chart.set_options",
                    json!({
                        "slide": slide_id,
                        "object": object_id,
                        "patterns": pat,
                    }),
                ));
            }
        });

        // Number format (Auto | Integer | Decimal | Percent — no Currency)
        inspector_row(ui, "Number format", |ui| {
            egui::ComboBox::from_id_salt(("chart_fmt_combo", object_id))
                .width(ui.available_width().max(80.0))
                .selected_text(chart_format_label(*number_format))
                .show_ui(ui, |ui| {
                    for fmt in [
                        ChartNumberFormat::Auto,
                        ChartNumberFormat::Integer,
                        ChartNumberFormat::Decimal,
                        ChartNumberFormat::Percent,
                    ] {
                        if ui
                            .selectable_label(*number_format == fmt, chart_format_label(fmt))
                            .clicked()
                            && *number_format != fmt
                        {
                            actions.push((
                                "chart.set_options",
                                json!({
                                    "slide": slide_id,
                                    "object": object_id,
                                    "number_format": fmt,
                                }),
                            ));
                        }
                    }
                });
        });

        // Prefix & Suffix (at most 8 chars each, omitted when empty)
        inspector_row(ui, "Prefix", |ui| match &prefix_tr {
            Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
                crate::languages::show_needs_main_language_notice(ui);
            }
            Some(
                tr @ crate::languages::PropertyTranslation::Unit {
                    language,
                    unit_id,
                    value,
                    source,
                },
            ) => {
                let mut edit = egui::TextEdit::singleline(&mut drafts.prefix)
                    .align(crate::i18n::start_align2(egui::Align::Center))
                    .id(id_prefix)
                    .char_limit(CHART_MAX_AFFIX_CHARS)
                    .desired_width(f32::INFINITY);
                if let Some(hint) = tr.hint() {
                    edit = edit.hint_text(hint);
                }
                let r = crate::widgets::text_field_sized(
                    ui,
                    vec2(
                        ui.available_width().max(40.0),
                        coursecraft_render::CONTROL_COMPACT,
                    ),
                    edit,
                );
                if is_committed(&r, ui) && drafts.prefix != *value {
                    actions.push(crate::languages::set_property_translation_action(
                        language,
                        unit_id,
                        source,
                        &drafts.prefix,
                    ));
                }
            }
            None => {
                let r = crate::widgets::text_field_sized(
                    ui,
                    vec2(
                        ui.available_width().max(40.0),
                        coursecraft_render::CONTROL_COMPACT,
                    ),
                    egui::TextEdit::singleline(&mut drafts.prefix)
                        .align(crate::i18n::start_align2(egui::Align::Center))
                        .id(id_prefix)
                        .char_limit(CHART_MAX_AFFIX_CHARS)
                        .hint_text(crate::widgets::hint_text(ui, crate::tl!("None")))
                        .desired_width(f32::INFINITY),
                );
                if is_committed(&r, ui) && drafts.prefix != model_prefix {
                    let next = if drafts.prefix.is_empty() {
                        Json::Null
                    } else {
                        json!(drafts.prefix)
                    };
                    actions.push((
                        "chart.set_options",
                        json!({ "slide": slide_id, "object": object_id, "prefix": next }),
                    ));
                }
            }
        });
        inspector_row(ui, "Suffix", |ui| match &suffix_tr {
            Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
                crate::languages::show_needs_main_language_notice(ui);
            }
            Some(
                tr @ crate::languages::PropertyTranslation::Unit {
                    language,
                    unit_id,
                    value,
                    source,
                },
            ) => {
                let mut edit = egui::TextEdit::singleline(&mut drafts.suffix)
                    .align(crate::i18n::start_align2(egui::Align::Center))
                    .id(id_suffix)
                    .char_limit(CHART_MAX_AFFIX_CHARS)
                    .desired_width(f32::INFINITY);
                if let Some(hint) = tr.hint() {
                    edit = edit.hint_text(hint);
                }
                let r = crate::widgets::text_field_sized(
                    ui,
                    vec2(
                        ui.available_width().max(40.0),
                        coursecraft_render::CONTROL_COMPACT,
                    ),
                    edit,
                );
                if is_committed(&r, ui) && drafts.suffix != *value {
                    actions.push(crate::languages::set_property_translation_action(
                        language,
                        unit_id,
                        source,
                        &drafts.suffix,
                    ));
                }
            }
            None => {
                let r = crate::widgets::text_field_sized(
                    ui,
                    vec2(
                        ui.available_width().max(40.0),
                        coursecraft_render::CONTROL_COMPACT,
                    ),
                    egui::TextEdit::singleline(&mut drafts.suffix)
                        .align(crate::i18n::start_align2(egui::Align::Center))
                        .id(id_suffix)
                        .char_limit(CHART_MAX_AFFIX_CHARS)
                        .hint_text(crate::widgets::hint_text(ui, crate::tl!("None")))
                        .desired_width(f32::INFINITY),
                );
                if is_committed(&r, ui) && drafts.suffix != model_suffix {
                    let next = if drafts.suffix.is_empty() {
                        Json::Null
                    } else {
                        json!(drafts.suffix)
                    };
                    actions.push((
                        "chart.set_options",
                        json!({ "slide": slide_id, "object": object_id, "suffix": next }),
                    ));
                }
            }
        });

        // Axes (disabled with reason for Pie and Doughnut)
        inspector_separator(ui);
        inspector_section_header(ui, crate::tl!("Axes"));
        let has_axes = !chart_kind.is_pie_like();
        let no_axes_reason = crate::tl!("Pie and doughnut charts have no axes");
        let small_lh = coursecraft_render::ui_line_height(ui.ctx(), coursecraft_render::SIZE_SMALL);
        if !has_axes {
            ui.add(
                egui::Label::new(
                    RichText::new(no_axes_reason)
                        .size(coursecraft_render::SIZE_SMALL)
                        .color(p.text_secondary)
                        .line_height(small_lh),
                )
                .wrap(),
            );
        }
        ui.add_enabled_ui(has_axes, |ui| {
            inspector_row(ui, "Category axis", |ui| match &cat_axis_tr {
                Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
                    crate::languages::show_needs_main_language_notice(ui);
                }
                Some(
                    tr @ crate::languages::PropertyTranslation::Unit {
                        language,
                        unit_id,
                        value,
                        source,
                    },
                ) => {
                    let mut edit = egui::TextEdit::singleline(&mut drafts.cat_axis)
                        .align(crate::i18n::start_align2(egui::Align::Center))
                        .id(id_cat_axis)
                        .desired_width(f32::INFINITY);
                    if let Some(hint) = tr.hint() {
                        edit = edit.hint_text(hint);
                    }
                    let r = crate::widgets::text_field_sized(
                        ui,
                        vec2(
                            ui.available_width().max(40.0),
                            coursecraft_render::CONTROL_COMPACT,
                        ),
                        edit,
                    )
                    .on_disabled_hover_text(no_axes_reason);
                    if has_axes && is_committed(&r, ui) && drafts.cat_axis != *value {
                        actions.push(crate::languages::set_property_translation_action(
                            language,
                            unit_id,
                            source,
                            &drafts.cat_axis,
                        ));
                    }
                }
                None => {
                    let r = crate::widgets::text_field_sized(
                        ui,
                        vec2(
                            ui.available_width().max(40.0),
                            coursecraft_render::CONTROL_COMPACT,
                        ),
                        egui::TextEdit::singleline(&mut drafts.cat_axis)
                            .align(crate::i18n::start_align2(egui::Align::Center))
                            .id(id_cat_axis)
                            .desired_width(f32::INFINITY),
                    )
                    .on_disabled_hover_text(no_axes_reason);
                    if has_axes && is_committed(&r, ui) && drafts.cat_axis != model_cat_axis {
                        let next = if drafts.cat_axis.trim().is_empty() {
                            Json::Null
                        } else {
                            json!(drafts.cat_axis.trim())
                        };
                        actions.push((
                            "chart.set_options",
                            json!({
                                "slide": slide_id,
                                "object": object_id,
                                "category_axis_title": next,
                            }),
                        ));
                    }
                }
            });
            inspector_row(ui, "Value axis", |ui| match &val_axis_tr {
                Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
                    crate::languages::show_needs_main_language_notice(ui);
                }
                Some(
                    tr @ crate::languages::PropertyTranslation::Unit {
                        language,
                        unit_id,
                        value,
                        source,
                    },
                ) => {
                    let mut edit = egui::TextEdit::singleline(&mut drafts.val_axis)
                        .align(crate::i18n::start_align2(egui::Align::Center))
                        .id(id_val_axis)
                        .desired_width(f32::INFINITY);
                    if let Some(hint) = tr.hint() {
                        edit = edit.hint_text(hint);
                    }
                    let r = crate::widgets::text_field_sized(
                        ui,
                        vec2(
                            ui.available_width().max(40.0),
                            coursecraft_render::CONTROL_COMPACT,
                        ),
                        edit,
                    )
                    .on_disabled_hover_text(no_axes_reason);
                    if has_axes && is_committed(&r, ui) && drafts.val_axis != *value {
                        actions.push(crate::languages::set_property_translation_action(
                            language,
                            unit_id,
                            source,
                            &drafts.val_axis,
                        ));
                    }
                }
                None => {
                    let r = crate::widgets::text_field_sized(
                        ui,
                        vec2(
                            ui.available_width().max(40.0),
                            coursecraft_render::CONTROL_COMPACT,
                        ),
                        egui::TextEdit::singleline(&mut drafts.val_axis)
                            .align(crate::i18n::start_align2(egui::Align::Center))
                            .id(id_val_axis)
                            .desired_width(f32::INFINITY),
                    )
                    .on_disabled_hover_text(no_axes_reason);
                    if has_axes && is_committed(&r, ui) && drafts.val_axis != model_val_axis {
                        let next = if drafts.val_axis.trim().is_empty() {
                            Json::Null
                        } else {
                            json!(drafts.val_axis.trim())
                        };
                        actions.push((
                            "chart.set_options",
                            json!({
                                "slide": slide_id,
                                "object": object_id,
                                "value_axis_title": next,
                            }),
                        ));
                    }
                }
            });

            let parsed_min = parse_opt_f64(&drafts.min, decimal_comma);
            let parsed_max = parse_opt_f64(&drafts.max, decimal_comma);
            let order_err = matches!(
                (parsed_min, parsed_max),
                (Ok(Some(lo)), Ok(Some(hi))) if lo >= hi
            );
            inspector_row(ui, "Min", |ui| {
                let r = crate::widgets::text_field_sized(
                    ui,
                    vec2(
                        ui.available_width().max(40.0),
                        coursecraft_render::CONTROL_COMPACT,
                    ),
                    egui::TextEdit::singleline(&mut drafts.min)
                        .align(egui::Align2::LEFT_CENTER)
                        .id(id_min)
                        .hint_text(crate::widgets::hint_text(ui, crate::tl!("Auto")))
                        .desired_width(f32::INFINITY),
                )
                .on_disabled_hover_text(no_axes_reason);
                if has_axes
                    && is_committed(&r, ui)
                    && let Ok(v) = parsed_min
                    && !order_err
                    && drafts.min != model_min
                {
                    actions.push((
                        "chart.set_options",
                        json!({
                            "slide": slide_id,
                            "object": object_id,
                            "min": v,
                        }),
                    ));
                }
            });
            inspector_row(ui, "Max", |ui| {
                let r = crate::widgets::text_field_sized(
                    ui,
                    vec2(
                        ui.available_width().max(40.0),
                        coursecraft_render::CONTROL_COMPACT,
                    ),
                    egui::TextEdit::singleline(&mut drafts.max)
                        .align(egui::Align2::LEFT_CENTER)
                        .id(id_max)
                        .hint_text(crate::widgets::hint_text(ui, crate::tl!("Auto")))
                        .desired_width(f32::INFINITY),
                )
                .on_disabled_hover_text(no_axes_reason);
                if has_axes
                    && is_committed(&r, ui)
                    && let Ok(v) = parsed_max
                    && !order_err
                    && drafts.max != model_max
                {
                    actions.push((
                        "chart.set_options",
                        json!({
                            "slide": slide_id,
                            "object": object_id,
                            "max": v,
                        }),
                    ));
                }
            });
            if has_axes && (parsed_min.is_err() || parsed_max.is_err()) {
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::tl!("Enter a number or leave blank for Auto"))
                            .size(coursecraft_render::SIZE_SMALL)
                            .color(p.danger)
                            .line_height(small_lh),
                    )
                    .wrap(),
                );
            } else if has_axes && order_err {
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::tl!("Min must be smaller than Max"))
                            .size(coursecraft_render::SIZE_SMALL)
                            .color(p.danger)
                            .line_height(small_lh),
                    )
                    .wrap(),
                );
            }
        });

        // Series colours (or slice colours for pie/doughnut)
        inspector_separator(ui);
        if chart_kind.is_pie_like() {
            inspector_section_header(ui, crate::tl!("Slice colours"));
            for (i, cat_name) in categories.iter().enumerate() {
                if let Some(hex) = drafts.point_colors.get_mut(i) {
                    let row_label = if cat_name.trim().is_empty() {
                        crate::i18n::translate_with("Slice {n}", &[("n", &(i + 1).to_string())])
                    } else {
                        cat_name.clone()
                    };
                    let salt = match i {
                        0 => "chart_pt_c0",
                        1 => "chart_pt_c1",
                        2 => "chart_pt_c2",
                        3 => "chart_pt_c3",
                        4 => "chart_pt_c4",
                        5 => "chart_pt_c5",
                        _ => "chart_pt_cn",
                    };
                    let automatic = automatic_slice(i);
                    let ((resp, valid), toggled) = ui
                        .push_id(("chart_pt_color_row", i), |ui| {
                            show_chart_color_row(ui, &row_label, hex, salt, automatic)
                        })
                        .inner;
                    let model_hex = model_point_colors.get(i).map(String::as_str).unwrap_or("");
                    let committed = valid && is_committed(&resp, ui) && hex.trim() != model_hex;
                    if committed {
                        super::remember_color(ui.ctx(), hex);
                        actions.push((
                            "chart.set_series_color",
                            json!({
                                "slide": slide_id,
                                "object": object_id,
                                "series": 0,
                                "point": i,
                                "color": hex.trim(),
                            }),
                        ));
                    } else if toggled {
                        // Off keeps the colour on the slide as the author's own.
                        let color = if automatic { model_hex } else { "auto" };
                        actions.push((
                            "chart.set_series_color",
                            json!({
                                "slide": slide_id,
                                "object": object_id,
                                "series": 0,
                                "point": i,
                                "color": color,
                            }),
                        ));
                    } else if !resp.has_focus() && *hex != model_hex {
                        *hex = model_hex.to_owned();
                    }
                }
            }
        } else {
            inspector_section_header(ui, crate::tl!("Series colours"));
            for (i, ser) in series.iter().enumerate() {
                if let Some(hex) = drafts.series_colors.get_mut(i) {
                    let row_label = if ser.name.trim().is_empty() {
                        crate::i18n::translate_with("Series {n}", &[("n", &(i + 1).to_string())])
                    } else {
                        ser.name.clone()
                    };
                    let salt = match i {
                        0 => "chart_ser_c0",
                        1 => "chart_ser_c1",
                        2 => "chart_ser_c2",
                        3 => "chart_ser_c3",
                        4 => "chart_ser_c4",
                        5 => "chart_ser_c5",
                        _ => "chart_ser_cn",
                    };
                    let automatic = ser.color.is_none();
                    let ((resp, valid), toggled) = ui
                        .push_id(("chart_ser_color_row", i), |ui| {
                            show_chart_color_row(ui, &row_label, hex, salt, automatic)
                        })
                        .inner;
                    let model_hex = model_series_colors.get(i).map(String::as_str).unwrap_or("");
                    let committed = valid && is_committed(&resp, ui) && hex.trim() != model_hex;
                    if committed {
                        super::remember_color(ui.ctx(), hex);
                        actions.push((
                            "chart.set_series_color",
                            json!({
                                "slide": slide_id,
                                "object": object_id,
                                "series": i,
                                "color": hex.trim(),
                            }),
                        ));
                    } else if toggled {
                        // Off keeps the colour on the slide as the author's own.
                        let color = if automatic { model_hex } else { "auto" };
                        actions.push((
                            "chart.set_series_color",
                            json!({
                                "slide": slide_id,
                                "object": object_id,
                                "series": i,
                                "color": color,
                            }),
                        ));
                    } else if !resp.has_focus() && *hex != model_hex {
                        *hex = model_hex.to_owned();
                    }
                }
            }
        }

        // Appearance
        inspector_separator(ui);
        inspector_section_header(ui, crate::tl!("Appearance"));
        inspector_row(ui, "Font", |ui| {
            let selected_font = font.as_deref().unwrap_or(crate::tl!("Theme default"));
            egui::ComboBox::from_id_salt(("chart_font_combo", object_id))
                .width(ui.available_width().max(80.0))
                .selected_text(selected_font)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(font.is_none(), crate::tl!("Theme default"))
                        .clicked()
                        && font.is_some()
                    {
                        actions.push((
                            "chart.set_options",
                            json!({ "slide": slide_id, "object": object_id, "font": Json::Null }),
                        ));
                    }
                    for fam in font_families {
                        if ui
                            .selectable_label(font.as_deref() == Some(fam.as_str()), fam)
                            .clicked()
                            && font.as_deref() != Some(fam.as_str())
                        {
                            actions.push((
                                "chart.set_options",
                                json!({ "slide": slide_id, "object": object_id, "font": fam }),
                            ));
                        }
                    }
                });
        });

        inspector_row(ui, "Text size", |ui| {
            let r = crate::widgets::text_field_sized(
                ui,
                vec2(
                    ui.available_width().max(40.0),
                    coursecraft_render::CONTROL_COMPACT,
                ),
                egui::TextEdit::singleline(&mut drafts.text_size)
                    .align(egui::Align2::LEFT_CENTER)
                    .id(id_size)
                    .hint_text(crate::widgets::hint_text(ui, crate::tl!("Auto")))
                    .desired_width(f32::INFINITY),
            );
            let parsed_size = parse_text_size(&drafts.text_size);
            if parsed_size.is_err() {
                ui.painter().rect_stroke(
                    r.rect,
                    egui::CornerRadius::same(4),
                    Stroke::new(1.5, p.danger),
                    egui::StrokeKind::Outside,
                );
            } else if is_committed(&r, ui)
                && let Ok(v) = parsed_size
                && drafts.text_size != model_size
            {
                actions.push((
                    "chart.set_options",
                    json!({ "slide": slide_id, "object": object_id, "text_size": v }),
                ));
            }
        });

        inspector_row(ui, "Style", |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (key, on, label, tip) in [
                (
                    "bold",
                    *bold,
                    RichText::new("B").strong(),
                    crate::tl!("Bold"),
                ),
                (
                    "italic",
                    *italic,
                    RichText::new("I").italics(),
                    crate::tl!("Italic"),
                ),
            ] {
                if crate::widgets::mixed_toggle(ui, label, Some(on), tip).clicked() {
                    let mut params = json!({ "slide": slide_id, "object": object_id });
                    params[key] = json!(!on);
                    actions.push(("chart.set_options", params));
                }
            }
        });

        let (tc_resp, tc_valid) = show_color_field(
            ui,
            crate::tl!("Text colour"),
            &mut drafts.text_color,
            "chart_text_color",
        );
        let tc_committed =
            tc_valid && is_committed(&tc_resp, ui) && drafts.text_color.trim() != model_text_color;
        if tc_committed {
            super::remember_color(ui.ctx(), &drafts.text_color);
            actions.push((
                "chart.set_options",
                json!({
                    "slide": slide_id,
                    "object": object_id,
                    "text_color": drafts.text_color.trim(),
                }),
            ));
        } else if !tc_resp.has_focus() && drafts.text_color != model_text_color {
            drafts.text_color = model_text_color.clone();
        }
        if text_color.is_some() {
            inspector_row(ui, "", |ui| {
                if ui.button(crate::tl!("Reset text colour")).clicked() {
                    actions.push((
                        "chart.set_options",
                        json!({
                            "slide": slide_id,
                            "object": object_id,
                            "text_color": Json::Null,
                        }),
                    ));
                }
            });
        }

        let (bg_resp, bg_valid) = show_color_field(
            ui,
            crate::tl!("Background"),
            &mut drafts.background,
            "chart_bg_color",
        );
        let bg_committed = bg_valid
            && !drafts.background.trim().is_empty()
            && is_committed(&bg_resp, ui)
            && drafts.background.trim() != model_bg_color;
        if bg_committed {
            super::remember_color(ui.ctx(), &drafts.background);
            actions.push((
                "chart.set_options",
                json!({
                    "slide": slide_id,
                    "object": object_id,
                    "background": drafts.background.trim(),
                }),
            ));
        } else if !bg_resp.has_focus() && drafts.background != model_bg_color {
            drafts.background = model_bg_color.clone();
        }
        if background.is_some() {
            inspector_row(ui, "", |ui| {
                if ui.button(crate::tl!("Clear background")).clicked() {
                    actions.push((
                        "chart.set_options",
                        json!({
                            "slide": slide_id,
                            "object": object_id,
                            "background": Json::Null,
                        }),
                    ));
                }
            });
        }
    });

    open_grid
}

#[cfg(test)]
mod chart_bound_tests {
    use super::{format_opt_f64, parse_opt_f64};

    #[test]
    fn the_ends_of_the_axis_are_written_as_the_slides_write_numbers() {
        for (comma, text) in [(false, "1234.5"), (true, "1234,5")] {
            assert_eq!(format_opt_f64(Some(1234.5), comma), text);
            assert_eq!(parse_opt_f64(text, comma), Ok(Some(1234.5)));
        }
        assert_eq!(parse_opt_f64("1.234", true), Ok(Some(1234.0)));
        assert_eq!(parse_opt_f64("", true), Ok(None));
    }
}
