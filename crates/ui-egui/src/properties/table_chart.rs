use super::{
    PropertiesState, inspector_row, inspector_section_header, inspector_separator, is_committed,
    shape_text::TextControlsOptions, show_color_field, show_paragraph_controls, show_text_controls,
};
use egui::{DragValue, RichText, Ui};
use serde_json::Value as Json;

#[allow(clippy::too_many_arguments)]
pub(super) fn show_table_controls(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    object_id: &str,
    columns: &[f32],
    rows: &[coursecraft_course::TableRow],
    borders: &coursecraft_course::TableBorders,
    header_row: bool,
    selected_cell: Option<(usize, usize)>,
    font_families: &[String],
    slides: &[(String, String)],
    actions: &mut Vec<(&'static str, Json)>,
    system_fonts: Option<&[crate::SystemFontChoice]>,
    font_requests: &mut Vec<crate::EditorRequest>,
) {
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

    inspector_row(ui, "Header row", |ui| {
        let mut checked = header_row;
        if ui.checkbox(&mut checked, "").changed() {
            actions.push((
                "table.set_header_row",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "header_row": checked,
                }),
            ));
        }
    });

    let has_cell = selected_cell.is_some();
    if has_cell {
        // Keep `has_cell` used cleanly; the extracted helper computes it too.
    }
    show_table_rows_columns_controls(
        ui,
        slide_id,
        object_id,
        columns.len(),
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

    inspector_separator(ui);
    inspector_section_header(ui, "Borders");
    show_table_outer_inner_borders(ui, props, slide_id, object_id, borders, actions);
}

/// Shared Rows and Columns insert/delete controls for the Format inspector and
/// the Table settings panel.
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

/// Shared Outer and Inner table border controls for the Format inspector and
/// the Table settings panel.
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
