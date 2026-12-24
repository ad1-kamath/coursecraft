//! Table and chart import helpers for PPTX.

use std::collections::{BTreeMap, HashMap};

use coursecraft_course::{
    Color, DashStyle, LineJoin, Object, ObjectKind, Outline, TableBorders, TableCell, TableRow,
    Timing, VAlign, normalize_table_fractions,
};

use crate::SkipKind;
use crate::SlideContext;
use crate::archive::Entries;
use crate::master_layout::{GroupTransform, SlideLayout, clamp_object_frame};
use crate::shapes::{
    extract_dash_from_ln, extract_join_from_ln, normalized_pptx_rotation, xfrm_flips, xfrm_rotation,
};
use crate::text::{TextLinkContext, extract_text_runs};
use crate::theme::{ThemePalette, resolve_first_color_child, resolve_solid_fill};
use crate::xml_tree::{XmlNode, attr_flag, attr_span, parse_emu, parse_emu_offset, parse_xml_tree};

#[derive(Debug, Clone, Default)]
struct TablePartStyle {
    fill: Option<Color>,
    text_color: Option<Color>,
    bold: Option<bool>,
    border: Option<Outline>,
}

#[derive(Debug, Clone, Default)]
struct TableStyleDef {
    whole: TablePartStyle,
    first_row: TablePartStyle,
    last_row: TablePartStyle,
    first_col: TablePartStyle,
    last_col: TablePartStyle,
    band1_h: TablePartStyle,
    band2_h: TablePartStyle,
    band1_v: TablePartStyle,
    band2_v: TablePartStyle,
}

fn parse_table_part_style(node: &XmlNode, theme: &ThemePalette) -> TablePartStyle {
    let tc_style = node.child("tcStyle");
    let fill = tc_style
        .and_then(|s| s.child("fill"))
        .and_then(|f| resolve_solid_fill(f, theme));
    let border = tc_style.and_then(|s| s.child("tcBdr")).and_then(|bdr| {
        ["insideH", "insideV", "top", "bottom", "left", "right"]
            .iter()
            .find_map(|side| {
                let ln = bdr.child(side)?.child("ln")?;
                if ln.child("noFill").is_some() {
                    return None;
                }
                let color = resolve_solid_fill(ln, theme)?;
                let width = ln
                    .attr("w")
                    .and_then(|v| v.trim().parse::<f64>().ok())
                    .map_or(1.0, |emu| (emu / 12700.0) as f32)
                    .clamp(0.5, 10.0);
                let (join, miter_limit) = extract_join_from_ln(ln);
                Some(Outline {
                    color,
                    width,
                    dash: DashStyle::Solid,
                    dash_pattern: None,
                    join,
                    miter_limit,
                })
            })
    });
    let tx_style = node.child("tcTxStyle");
    let text_color = tx_style.and_then(|t| resolve_first_color_child(t, theme));
    let bold = tx_style
        .and_then(|t| t.attr("b"))
        .map(|b| b == "on" || b == "1");
    TablePartStyle {
        fill,
        text_color,
        bold,
        border,
    }
}

#[derive(Default)]
pub(crate) struct TableStyleSet {
    styles: HashMap<String, TableStyleDef>,
}

pub(crate) fn parse_table_styles(entries: &Entries<'_>, theme: &ThemePalette) -> TableStyleSet {
    let mut set = TableStyleSet::default();
    let Some(bytes) = entries.get("ppt/tableStyles.xml") else {
        return set;
    };
    let Ok(xml_str) = std::str::from_utf8(&bytes) else {
        return set;
    };
    let Ok(root) = parse_xml_tree(xml_str, "ppt/tableStyles.xml", 32) else {
        return set;
    };
    for style_node in root.children_named("tblStyle") {
        let Some(id) = style_node.attr("styleId") else {
            continue;
        };
        let mut def = TableStyleDef::default();
        if let Some(part) = style_node.child("wholeTbl") {
            def.whole = parse_table_part_style(part, theme);
        }
        if let Some(part) = style_node.child("firstRow") {
            def.first_row = parse_table_part_style(part, theme);
        }
        if let Some(part) = style_node.child("lastRow") {
            def.last_row = parse_table_part_style(part, theme);
        }
        if let Some(part) = style_node.child("firstCol") {
            def.first_col = parse_table_part_style(part, theme);
        }
        if let Some(part) = style_node.child("lastCol") {
            def.last_col = parse_table_part_style(part, theme);
        }
        if let Some(part) = style_node.child("band1H") {
            def.band1_h = parse_table_part_style(part, theme);
        }
        if let Some(part) = style_node.child("band2H") {
            def.band2_h = parse_table_part_style(part, theme);
        }
        if let Some(part) = style_node.child("band1V") {
            def.band1_v = parse_table_part_style(part, theme);
        }
        if let Some(part) = style_node.child("band2V") {
            def.band2_v = parse_table_part_style(part, theme);
        }
        set.styles.insert(id.to_ascii_uppercase(), def);
    }
    set
}

pub(crate) fn blend_hex_colors(a: &str, b: &str, t: f32) -> Color {
    let parse = |s: &str| -> (f32, f32, f32) {
        let h = s.trim_start_matches('#');
        if h.len() >= 6 && h.is_ascii() {
            let r = u8::from_str_radix(&h[0..2], 16).unwrap_or(0) as f32;
            let g = u8::from_str_radix(&h[2..4], 16).unwrap_or(0) as f32;
            let bl = u8::from_str_radix(&h[4..6], 16).unwrap_or(0) as f32;
            (r, g, bl)
        } else {
            (217.0, 217.0, 217.0)
        }
    };
    let (ar, ag, ab) = parse(a);
    let (br, bg, bb) = parse(b);
    let t = t.clamp(0.0, 1.0);
    let mix = |x: f32, y: f32| (x + (y - x) * t).round().clamp(0.0, 255.0) as u8;
    Color(format!(
        "#{:02X}{:02X}{:02X}",
        mix(ar, br),
        mix(ag, bg),
        mix(ab, bb)
    ))
}

fn default_table_grid_outline(layout: SlideLayout) -> Outline {
    Outline {
        color: Color("#000000".to_string()),
        width: ((12_700.0 * layout.scale) as f32).clamp(0.5, 50.0),
        dash: DashStyle::Solid,
        dash_pattern: None,
        join: LineJoin::Miter,
        miter_limit: None,
    }
}

fn builtin_table_style(
    style_id: &str,
    theme: &ThemePalette,
    layout: SlideLayout,
) -> Option<TableStyleDef> {
    let id = style_id.trim().to_ascii_uppercase();
    // Standard Office built-in Medium Style 2 (Accent 1..6) and Light/No-Style grids.
    let accent_key = match id.as_str() {
        "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}" | "{9DCAF9ED-07DC-4A11-8D7F-57B35C25682E}" => {
            Some("accent1")
        }
        "{21E4AEA4-8DFA-4A89-87EB-49C32662AFE0}" | "{D113A9D2-9D6B-4929-AA2D-F23B5EE8CBE7}" => {
            Some("accent2")
        }
        "{F5AB1C69-6EDB-4FF4-983F-18BD219EF322}" | "{18603FDC-E32A-4AB5-989C-0864C322B819}" => {
            Some("accent3")
        }
        "{00A15C55-8517-42AA-B614-E9B94910E393}" | "{306799F8-075E-4A3A-A7F6-7FBC6576F1A4}" => {
            Some("accent4")
        }
        "{7DF18680-E054-41AD-8BC1-D1AEF772440D}" | "{E269D01E-BC32-4049-B463-5C60D7B0CCD2}" => {
            Some("accent5")
        }
        "{93296810-A885-4BE3-A3E7-6D5BEEA58F35}" | "{B508A5F1-E17E-4042-9D08-0E8B325DF00B}" => {
            Some("accent6")
        }
        "{5940675A-B579-460E-94D1-54222C63F5DA}" => {
            return Some(TableStyleDef {
                whole: TablePartStyle {
                    border: Some(default_table_grid_outline(layout)),
                    ..Default::default()
                },
                ..Default::default()
            });
        }
        "{2D5ABB26-0587-4C30-8999-92F81FD0307C}" => {
            return Some(TableStyleDef::default());
        }
        _ => None,
    }?;
    let accent = theme
        .slots
        .get(accent_key)
        .map(|&(r, g, b)| Color(format!("#{r:02X}{g:02X}{b:02X}")))
        .unwrap_or_else(|| Color("#4472C4".to_string()));
    let band1 = blend_hex_colors("#FFFFFF", &accent.0, 0.22);
    let band2 = blend_hex_colors("#FFFFFF", &accent.0, 0.10);
    let border = Some(Outline {
        color: Color("#FFFFFF".to_string()),
        width: 1.0,
        dash: DashStyle::Solid,
        dash_pattern: None,
        join: LineJoin::Miter,
        miter_limit: None,
    });
    Some(TableStyleDef {
        whole: TablePartStyle {
            fill: Some(band2.clone()),
            border: border.clone(),
            ..Default::default()
        },
        first_row: TablePartStyle {
            fill: Some(accent),
            text_color: Some(Color("#FFFFFF".to_string())),
            bold: Some(true),
            border: border.clone(),
        },
        last_row: TablePartStyle {
            bold: Some(true),
            border: border.clone(),
            ..Default::default()
        },
        first_col: TablePartStyle {
            bold: Some(true),
            ..Default::default()
        },
        last_col: TablePartStyle {
            bold: Some(true),
            ..Default::default()
        },
        band1_h: TablePartStyle {
            fill: Some(band1),
            border,
            ..Default::default()
        },
        band2_h: TablePartStyle {
            fill: Some(band2),
            ..Default::default()
        },
        ..Default::default()
    })
}

/// Import one `p:graphicFrame` whose graphic data holds an `a:tbl`.
pub(crate) fn process_table(
    frame_node: &XmlNode,
    transform: GroupTransform,
    cx: &mut SlideContext<'_, '_>,
) {
    let Some(tbl) = frame_node.find_descendant("tbl") else {
        return;
    };
    let Some(xfrm) = frame_node.child("xfrm") else {
        cx.tracker.report_skip(
            SkipKind::InvalidGeometry,
            "Table missing its graphic frame position",
        );
        return;
    };
    let (Some(off), Some(ext)) = (xfrm.child("off"), xfrm.child("ext")) else {
        cx.tracker.report_skip(
            SkipKind::InvalidGeometry,
            "Table missing off or ext geometry",
        );
        return;
    };
    let (Some(x), Some(y), Some(w), Some(h)) = (
        off.attr("x").and_then(parse_emu_offset),
        off.attr("y").and_then(parse_emu_offset),
        ext.attr("cx").and_then(parse_emu),
        ext.attr("cy").and_then(parse_emu),
    ) else {
        cx.tracker.report_skip(
            SkipKind::InvalidGeometry,
            "Table EMU coordinates invalid or huge",
        );
        return;
    };
    let own_rotation = xfrm_rotation(Some(xfrm));
    let (own_flip_h, own_flip_v) = xfrm_flips(Some(xfrm));
    let (root_x, root_y, root_w, root_h) = transform.apply(x, y, w, h);
    let frame = cx.layout.to_slide_px(root_x, root_y, root_w, root_h);

    let rows_nodes: Vec<&XmlNode> = tbl.children_named("tr").collect();
    let grid_nodes: Vec<&XmlNode> = tbl
        .child("tblGrid")
        .map(|grid| grid.children_named("gridCol").collect())
        .unwrap_or_default();
    let mut column_count = grid_nodes.len();
    if column_count == 0 {
        column_count = rows_nodes
            .iter()
            .map(|row| row.children_named("tc").count())
            .max()
            .unwrap_or(0);
    }
    if rows_nodes.is_empty() || column_count == 0 {
        return;
    }
    // Check the size before any allocation: a hostile grid of thousands of
    // columns and rows would otherwise build millions of cells (N80). The
    // model refuses such a table anyway.
    if rows_nodes.len() > coursecraft_course::TABLE_MAX_AXIS
        || column_count > coursecraft_course::TABLE_MAX_AXIS
        || rows_nodes.len().saturating_mul(column_count) > coursecraft_course::TABLE_MAX_CELLS
    {
        cx.tracker.report_skip(
            SkipKind::Table,
            format!(
                "Table with {} rows and {column_count} columns is too large and was skipped",
                rows_nodes.len()
            ),
        );
        return;
    }

    let mut column_widths: Vec<f64> = grid_nodes
        .iter()
        .filter_map(|node| node.attr("w").and_then(parse_emu))
        .collect();
    if column_widths.len() != column_count || !column_widths.iter().all(|value| *value > 0.0) {
        column_widths = vec![1.0; column_count];
    }
    let mut columns: Vec<f32> = column_widths.iter().map(|value| *value as f32).collect();
    normalize_table_fractions(&mut columns);

    let mut row_heights: Vec<f64> = rows_nodes
        .iter()
        .map(|node| node.attr("h").and_then(parse_emu).unwrap_or(0.0))
        .collect();
    if !row_heights.iter().all(|value| *value > 0.0) {
        row_heights = vec![1.0; rows_nodes.len()];
    }
    let mut heights: Vec<f32> = row_heights.iter().map(|value| *value as f32).collect();
    normalize_table_fractions(&mut heights);

    let tbl_pr = tbl.child("tblPr");
    let first_row = tbl_pr.is_some_and(|p| attr_flag(p, "firstRow"));
    let last_row = tbl_pr.is_some_and(|p| attr_flag(p, "lastRow"));
    let first_col = tbl_pr.is_some_and(|p| attr_flag(p, "firstCol"));
    let last_col = tbl_pr.is_some_and(|p| attr_flag(p, "lastCol"));
    let band_row = tbl_pr.is_some_and(|p| attr_flag(p, "bandRow"));
    let band_col = tbl_pr.is_some_and(|p| attr_flag(p, "bandCol"));
    let explicit_style_id = tbl_pr
        .and_then(|p| p.child("tableStyleId"))
        .map(|n| n.text.trim())
        .filter(|s| !s.is_empty());
    let lookup_style = |id: &str| -> Option<TableStyleDef> {
        let upper = id.to_ascii_uppercase();
        cx.table_styles
            .styles
            .get(&upper)
            .cloned()
            .or_else(|| builtin_table_style(&upper, cx.theme, *cx.layout))
    };
    let (table_style, apply_default_grid) = match explicit_style_id {
        Some(raw_id) => match lookup_style(raw_id) {
            Some(style) => (Some(style), false),
            None => {
                cx.tracker.report_skip(
                    SkipKind::Table,
                    format!("Table style {raw_id} not recognized; borders may differ"),
                );
                (None, false)
            }
        },
        None => (None, true),
    };

    let links = TextLinkContext {
        slide_rels: cx.slide_rels,
        slide_parts: cx.slide_parts,
    };
    let mut rows: Vec<TableRow> = Vec::with_capacity(rows_nodes.len());
    let mut border_acc = TableBorderAccumulator::default();

    for (row_index, row_node) in rows_nodes.iter().enumerate() {
        let mut cells: Vec<TableCell> = Vec::with_capacity(column_count);
        let mut column = 0usize;
        let mut remaining_h_merge = 0usize;
        for cell_node in row_node.children_named("tc") {
            if column >= column_count {
                break;
            }
            let h_merge = attr_flag(cell_node, "hMerge");
            let v_merge = attr_flag(cell_node, "vMerge");
            if h_merge && remaining_h_merge > 0 {
                remaining_h_merge -= 1;
                continue;
            }
            let col_span =
                attr_span(cell_node, "gridSpan").min(column_count.saturating_sub(column));
            let row_span = attr_span(cell_node, "rowSpan")
                .min(rows_nodes.len().saturating_sub(row_index).max(1));
            let merged = h_merge || v_merge;
            let props = cell_node.child("tcPr");
            if merged {
                cells.push(TableCell::default());
                column = column.saturating_add(1);
            } else {
                let mut part_fill: Option<Color> = None;
                let mut part_text_color: Option<Color> = None;
                let mut part_bold = false;
                if let Some(style) = &table_style {
                    let mut apply_part = |part: &TablePartStyle| {
                        if let Some(f) = &part.fill {
                            part_fill = Some(f.clone());
                        }
                        if let Some(tc) = &part.text_color {
                            part_text_color = Some(tc.clone());
                        }
                        if let Some(b) = part.bold {
                            part_bold = b;
                        }
                    };
                    apply_part(&style.whole);
                    if band_row {
                        let data_idx = row_index.saturating_sub(usize::from(first_row));
                        if !(first_row && row_index == 0) {
                            if data_idx % 2 == 0 {
                                apply_part(&style.band1_h);
                            } else {
                                apply_part(&style.band2_h);
                            }
                        }
                    }
                    if band_col {
                        let data_col = column.saturating_sub(usize::from(first_col));
                        if !(first_col && column == 0) {
                            if data_col % 2 == 0 {
                                apply_part(&style.band1_v);
                            } else {
                                apply_part(&style.band2_v);
                            }
                        }
                    }
                    if first_col && column == 0 {
                        apply_part(&style.first_col);
                    }
                    if last_col && column.saturating_add(col_span) >= column_count {
                        apply_part(&style.last_col);
                    }
                    if last_row && row_index + 1 == rows_nodes.len() {
                        apply_part(&style.last_row);
                    }
                    if first_row && row_index == 0 {
                        apply_part(&style.first_row);
                    }
                }

                let cell_fill = props
                    .and_then(|p| table_cell_fill(p, cx.theme))
                    .or(part_fill);
                let tc_valign = props.and_then(|p| p.attr("anchor")).map(|a| match a {
                    "ctr" => VAlign::Middle,
                    "b" => VAlign::Bottom,
                    _ => VAlign::Top,
                });
                let cell = cell_node
                    .child("txBody")
                    .map(|body| {
                        let mut info =
                            extract_text_runs(body, *cx.layout, Some(links), cx.theme, None);
                        if info.replaced_bullets > 0 {
                            cx.tracker.report_skip(
                                SkipKind::BulletSymbol,
                                "Bullet symbol replaced with a plain bullet",
                            );
                        }
                        if let Some(tc) = &part_text_color {
                            for run in &mut info.runs {
                                if run.color.is_none() {
                                    run.color = Some(tc.clone());
                                }
                            }
                            info.style.color = tc.clone();
                        }
                        if part_bold {
                            for run in &mut info.runs {
                                if run.bold.is_none() {
                                    run.bold = Some(true);
                                }
                            }
                        }
                        let has_body_anchor = body
                            .child("bodyPr")
                            .and_then(|bp| bp.attr("anchor"))
                            .is_some();
                        if !has_body_anchor && let Some(v) = tc_valign {
                            info.style.valign = v;
                        }
                        TableCell {
                            text: info.text,
                            style: info.style.clone(),
                            runs: info.runs,
                            paragraphs: info.paragraphs,
                            fill: cell_fill.clone(),
                            row_span: u8::try_from(row_span.max(1)).unwrap_or(u8::MAX),
                            col_span: u8::try_from(col_span.max(1)).unwrap_or(u8::MAX),
                            valign: info.style.valign,
                            ..TableCell::default()
                        }
                    })
                    .unwrap_or_else(|| TableCell {
                        fill: cell_fill,
                        row_span: u8::try_from(row_span.max(1)).unwrap_or(u8::MAX),
                        col_span: u8::try_from(col_span.max(1)).unwrap_or(u8::MAX),
                        valign: tc_valign.unwrap_or(VAlign::Top),
                        ..TableCell::default()
                    });
                border_acc.record_cell(
                    props,
                    column,
                    col_span,
                    column_count,
                    row_index,
                    row_span,
                    rows_nodes.len(),
                    *cx.layout,
                    cx.theme,
                );
                let span = col_span.max(1);
                cells.push(cell);
                for _ in 1..span {
                    cells.push(TableCell::default());
                }
                remaining_h_merge = span.saturating_sub(1);
                column = column.saturating_add(span);
            }
        }
        cells.resize(column_count, TableCell::default());
        rows.push(TableRow {
            height: heights.get(row_index).copied().unwrap_or(1.0),
            cells,
        });
    }

    let borders = border_acc.finish(table_style.as_ref(), apply_default_grid, *cx.layout);

    cx.tracker.table_count = cx.tracker.table_count.saturating_add(1);
    let name = frame_node
        .child("nvGraphicFramePr")
        .and_then(|nv| nv.child("cNvPr"))
        .and_then(|c| c.attr("name"))
        .unwrap_or("")
        .to_string();
    let id = format!("table{}", cx.tracker.table_count);
    let name = if name.is_empty() {
        format!("Table {}", cx.tracker.table_count)
    } else {
        name
    };
    let frame = clamp_object_frame(frame, cx.tracker);
    cx.objects.push(Object {
        former_group: None,
        place: None,
        button_set: None,
        id,
        name,
        kind: ObjectKind::Table {
            columns,
            rows,
            borders,
            header_row: first_row,
            // A resolved table style already gave the header cells their look.
            plain_header: first_row && table_style.is_some(),
            total_row: last_row,
            first_column: first_col,
            last_column: last_col,
            banded_rows: band_row,
            banded_columns: band_col,
            style: None,
        },
        frame,
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".to_string(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: normalized_pptx_rotation(transform.rotation + own_rotation),
        flip_h: transform.flip_h ^ own_flip_h,
        flip_v: transform.flip_v ^ own_flip_v,
        opacity: 1.0,
        shadow: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });
}

fn table_cell_fill(props: &XmlNode, theme: &ThemePalette) -> Option<Color> {
    resolve_solid_fill(props, theme)
}

enum SideLine {
    Solid(Outline),
    ExplicitNone,
    Inherited,
}

#[derive(Default)]
struct TableBorderAccumulator {
    outer_borders: Vec<Outline>,
    inner_borders: Vec<Outline>,
    outer_explicit_none: bool,
    outer_inherited: bool,
    inner_explicit_none: bool,
    inner_inherited: bool,
}

impl TableBorderAccumulator {
    #[allow(clippy::too_many_arguments)]
    fn record_cell(
        &mut self,
        props: Option<&XmlNode>,
        column: usize,
        col_span: usize,
        column_count: usize,
        row_index: usize,
        row_span: usize,
        row_count: usize,
        layout: SlideLayout,
        theme: &ThemePalette,
    ) {
        for (side, outer) in [
            ("lnL", column == 0),
            ("lnR", column.saturating_add(col_span) >= column_count),
            ("lnT", row_index == 0),
            ("lnB", row_index.saturating_add(row_span) >= row_count),
        ] {
            let side_line = match props {
                Some(p) => table_side_outline(p, side, layout, theme),
                None => SideLine::Inherited,
            };
            match (side_line, outer) {
                (SideLine::Solid(outline), true) => self.outer_borders.push(outline),
                (SideLine::Solid(outline), false) => self.inner_borders.push(outline),
                (SideLine::ExplicitNone, true) => self.outer_explicit_none = true,
                (SideLine::ExplicitNone, false) => self.inner_explicit_none = true,
                (SideLine::Inherited, true) => self.outer_inherited = true,
                (SideLine::Inherited, false) => self.inner_inherited = true,
            }
        }
    }

    fn finish(
        self,
        table_style: Option<&TableStyleDef>,
        apply_default_grid: bool,
        layout: SlideLayout,
    ) -> TableBorders {
        let style_border = table_style.and_then(|s| {
            s.whole
                .border
                .clone()
                .or_else(|| s.first_row.border.clone())
        });
        let resolve = |explicit: &[Outline], all_none: bool| -> Option<Outline> {
            if let Some(dom) = dominant_outline(explicit) {
                return Some(dom);
            }
            if table_style.is_some() {
                if all_none { None } else { style_border.clone() }
            } else if apply_default_grid {
                if all_none {
                    None
                } else {
                    Some(default_table_grid_outline(layout))
                }
            } else {
                None
            }
        };
        TableBorders {
            outer: resolve(
                &self.outer_borders,
                self.outer_explicit_none && !self.outer_inherited,
            ),
            inner: resolve(
                &self.inner_borders,
                self.inner_explicit_none && !self.inner_inherited,
            ),
            hide_style_edges: false,
        }
    }
}

fn table_side_outline(
    props: &XmlNode,
    side: &str,
    layout: SlideLayout,
    theme: &ThemePalette,
) -> SideLine {
    let Some(line) = props.child(side) else {
        return SideLine::Inherited;
    };
    if line.child("noFill").is_some() {
        return SideLine::ExplicitNone;
    }
    let color = resolve_solid_fill(line, theme).unwrap_or_else(|| Color("#000000".to_string()));
    let width = line
        .attr("w")
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map_or(1.0, |emu| (emu * layout.scale) as f32)
        .clamp(0.0, 50.0);
    if width <= 0.0 {
        return SideLine::ExplicitNone;
    }
    let (dash, dash_pattern) = extract_dash_from_ln(line);
    let (join, miter_limit) = extract_join_from_ln(line);
    SideLine::Solid(Outline {
        color,
        width,
        dash,
        dash_pattern,
        join,
        miter_limit,
    })
}

fn dominant_outline(candidates: &[Outline]) -> Option<Outline> {
    let mut counts: BTreeMap<String, (usize, Outline)> = BTreeMap::new();
    for outline in candidates {
        let key = format!(
            "{}|{:.3}|{:?}",
            outline.color.0, outline.width, outline.dash
        );
        let entry = counts.entry(key).or_insert((0, outline.clone()));
        entry.0 = entry.0.saturating_add(1);
    }
    counts
        .into_values()
        .max_by_key(|(count, _)| *count)
        .map(|(_, outline)| outline)
}
