//! Built-in table styles: what a [`TableStyle`] gives a cell that sets no fill
//! or border of its own.
//!
//! The looks are CourseCraft's own: tints and shades of one colour, a header
//! row and banded body rows. A cell's own fill and edges always win.

use crate::{Color, DashStyle, LineJoin, Outline, TablePreset, TableStyle};

/// Style options controlling which special rows and columns a table highlights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TableStyleOptions {
    pub header_row: bool,
    pub total_row: bool,
    pub first_column: bool,
    pub last_column: bool,
    pub banded_rows: bool,
    pub banded_columns: bool,
}

/// Where a cell sits, for a style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CellPlace {
    /// In the header row (the first row, with `header_row` on).
    pub header: bool,
    /// In the total row (the last row, with `total_row` on and not the header).
    pub total: bool,
    /// In the first column (with `first_column` on).
    pub first_col: bool,
    /// In the last column (with `last_column` on).
    pub last_col: bool,
    /// In a banded body row (every other body row, with `banded_rows` on).
    pub band: bool,
    /// In a banded body column (every other body column, with `banded_columns` on).
    pub band_col: bool,
}

impl CellPlace {
    /// The place of row `row` in a table with only `header_row` and `banded_rows`.
    #[must_use]
    pub fn of(row: usize, header_row: bool, banded_rows: bool) -> Self {
        let header = header_row && row == 0;
        let body = if header_row { row.wrapping_sub(1) } else { row };
        Self {
            header,
            band: banded_rows && !header && body % 2 == 1,
            ..Self::default()
        }
    }

    /// The place of `(row, col)` in a `row_count` × `col_count` table with `opts`.
    #[must_use]
    pub fn at(
        row: usize,
        col: usize,
        row_count: usize,
        col_count: usize,
        opts: TableStyleOptions,
    ) -> Self {
        let header = opts.header_row && row == 0;
        let total = opts.total_row && !header && row_count.checked_sub(1) == Some(row);
        let first_col = opts.first_column && col == 0;
        let last_col = opts.last_column && col_count.checked_sub(1) == Some(col);
        let body_row = if opts.header_row {
            row.wrapping_sub(1)
        } else {
            row
        };
        let band = opts.banded_rows && !header && !total && body_row % 2 == 1;
        let body_col = if opts.first_column {
            col.wrapping_sub(1)
        } else {
            col
        };
        let band_col = opts.banded_columns
            && !first_col
            && !last_col
            && !header
            && !total
            && body_col % 2 == 1;
        Self {
            header,
            total,
            first_col,
            last_col,
            band,
            band_col,
        }
    }
}

/// A style's look for one cell.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CellLook {
    pub fill: Option<Color>,
    /// Text colour, when the style sets one.
    pub text: Option<Color>,
    pub bold: bool,
    /// Edges in the order top, right, bottom, left.
    pub edges: [Option<Outline>; 4],
}

/// Every preset, in gallery order.
pub const TABLE_PRESETS: [TablePreset; 9] = [
    TablePreset::Grid,
    TablePreset::Light1,
    TablePreset::Light2,
    TablePreset::Light3,
    TablePreset::Medium1,
    TablePreset::Medium2,
    TablePreset::Medium3,
    TablePreset::Dark1,
    TablePreset::Dark2,
];

impl TablePreset {
    /// English label for the gallery tooltip.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Grid => "Grid",
            Self::Light1 => "Light 1",
            Self::Light2 => "Light 2",
            Self::Light3 => "Light 3",
            Self::Medium1 => "Medium 1",
            Self::Medium2 => "Medium 2",
            Self::Medium3 => "Medium 3",
            Self::Dark1 => "Dark 1",
            Self::Dark2 => "Dark 2",
        }
    }
}

const WHITE: (u8, u8, u8) = (255, 255, 255);
const BLACK: (u8, u8, u8) = (0, 0, 0);

fn rgb(color: &Color) -> Option<(u8, u8, u8)> {
    let hex = color.0.strip_prefix('#')?;
    let byte = |at: usize| {
        hex.get(at..at + 2)
            .and_then(|h| u8::from_str_radix(h, 16).ok())
    };
    Some((byte(0)?, byte(2)?, byte(4)?))
}

fn hex((r, g, b): (u8, u8, u8)) -> Color {
    Color(format!("#{r:02X}{g:02X}{b:02X}"))
}

/// `a` moved toward `b` by `t` (0 keeps `a`, 1 gives `b`).
fn mix(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    let channel = |x: u8, y: u8| {
        let v = f32::from(x) + (f32::from(y) - f32::from(x)) * t;
        // Clamped to 0..=255 above, so the cast keeps the value.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let v = v.round().clamp(0.0, 255.0) as u8;
        v
    };
    (channel(a.0, b.0), channel(a.1, b.1), channel(a.2, b.2))
}

fn line(color: (u8, u8, u8), width: f32) -> Outline {
    Outline {
        color: hex(color),
        width,
        dash: DashStyle::Solid,
        dash_pattern: None,
        join: LineJoin::Miter,
        miter_limit: None,
    }
}

fn all(color: (u8, u8, u8), width: f32) -> [Option<Outline>; 4] {
    let l = line(color, width);
    [Some(l.clone()), Some(l.clone()), Some(l.clone()), Some(l)]
}

/// The look `style` gives a cell at `place`. `text` is the theme text colour,
/// used by the grid preset. An unreadable style colour gives no look.
#[must_use]
pub fn cell_look(style: &TableStyle, place: CellPlace, text: &Color) -> CellLook {
    let Some(c) = rgb(&style.color) else {
        return CellLook::default();
    };
    let ink = rgb(text).unwrap_or(BLACK);
    let tint = |t: f32| mix(c, WHITE, t);
    let shade = |t: f32| mix(c, BLACK, t);
    let bold = place.header || place.total || place.first_col || place.last_col;
    let emphasized_col = place.first_col || place.last_col;
    let any_band = place.band || place.band_col;
    let both_bands = place.band && place.band_col;
    let band_tint = |single: f32, both: f32| {
        if both_bands {
            Some(tint(both))
        } else if any_band {
            Some(tint(single))
        } else {
            None
        }
    };
    let solid_header = |body: Option<(u8, u8, u8)>, single_t: f32, both_t: f32| {
        if place.header || emphasized_col {
            (Some(c), Some(WHITE), bold)
        } else if place.total {
            (body, None, true)
        } else if any_band {
            (band_tint(single_t, both_t), None, false)
        } else {
            (body, None, false)
        }
    };
    let ((fill, text, bold), edges) = match style.preset {
        TablePreset::Grid => {
            let mut edges = all(ink, 1.0);
            if place.total {
                edges[0] = Some(line(c, 2.0));
            }
            ((None, None, bold), edges)
        }
        TablePreset::Light1 => {
            let top = place.total.then(|| line(c, 2.0));
            let right = place.first_col.then(|| line(c, 2.0));
            let bottom = place.header.then(|| line(c, 2.0));
            let left = place.last_col.then(|| line(c, 2.0));
            let fill = if bold { None } else { band_tint(0.85, 0.73) };
            ((fill, None, bold), [top, right, bottom, left])
        }
        TablePreset::Light2 => {
            let mut edges = all(c, 1.0);
            if place.total {
                edges[0] = Some(line(c, 2.0));
            }
            (solid_header(None, 0.88, 0.76), edges)
        }
        TablePreset::Light3 => {
            let text_col = (place.header || emphasized_col).then_some(c);
            let rule = Some(line(c, 1.0));
            let top = if place.total {
                Some(line(c, 2.0))
            } else {
                rule.clone()
            };
            let fill = if bold { None } else { band_tint(0.9, 0.78) };
            ((fill, text_col, bold), [top, None, rule, None])
        }
        TablePreset::Medium1 => {
            let mut edges = all(c, 1.0);
            if place.total {
                edges[0] = Some(line(c, 2.0));
            }
            (solid_header(Some(WHITE), 0.8, 0.68), edges)
        }
        TablePreset::Medium2 => {
            let mut edges = all(WHITE, 2.0);
            if place.total && !emphasized_col {
                edges[0] = Some(line(c, 2.0));
            }
            (solid_header(Some(tint(0.8)), 0.65, 0.53), edges)
        }
        TablePreset::Medium3 => {
            let (fill, text_col) = if place.header || emphasized_col {
                (shade(0.5), Some(WHITE))
            } else if place.total {
                (tint(0.85), None)
            } else if both_bands {
                (tint(0.58), None)
            } else if any_band {
                (tint(0.7), None)
            } else {
                (tint(0.85), None)
            };
            let top = (place.total && !emphasized_col).then(|| line(c, 2.0));
            ((Some(fill), text_col, bold), [top, None, None, None])
        }
        TablePreset::Dark1 => {
            let fill = if place.header || place.total || emphasized_col {
                shade(0.7)
            } else if both_bands {
                shade(0.52)
            } else if any_band {
                shade(0.4)
            } else {
                shade(0.25)
            };
            let mut edges = all(WHITE, 1.0);
            if place.total {
                edges[0] = Some(line(WHITE, 2.0));
            }
            ((Some(fill), Some(WHITE), bold), edges)
        }
        TablePreset::Dark2 => {
            let fill = if place.header || place.total || emphasized_col {
                shade(0.5)
            } else if both_bands {
                shade(0.28)
            } else if any_band {
                shade(0.15)
            } else {
                c
            };
            let mut edges = all(WHITE, 1.0);
            if place.total {
                edges[0] = Some(line(WHITE, 2.0));
            }
            ((Some(fill), Some(WHITE), bold), edges)
        }
    };
    CellLook {
        fill: fill.map(hex),
        text: text.map(hex),
        bold,
        edges,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(preset: TablePreset) -> TableStyle {
        TableStyle {
            preset,
            color: Color("#2F6FEB".into()),
        }
    }

    #[test]
    fn bands_skip_the_header_and_alternate() {
        let bands: Vec<bool> = (0..5).map(|r| CellPlace::of(r, true, true).band).collect();
        assert_eq!(bands, [false, false, true, false, true]);
        let bands: Vec<bool> = (0..4).map(|r| CellPlace::of(r, false, true).band).collect();
        assert_eq!(bands, [false, true, false, true]);
        assert!(!CellPlace::of(1, true, false).band);
    }

    #[test]
    fn a_solid_header_is_the_colour_with_white_bold_text() {
        let text = Color("#000000".into());
        let look = cell_look(
            &style(TablePreset::Medium2),
            CellPlace::of(0, true, false),
            &text,
        );
        assert_eq!(look.fill, Some(Color("#2F6FEB".into())));
        assert_eq!(look.text, Some(Color("#FFFFFF".into())));
        assert!(look.bold);
        let body = cell_look(
            &style(TablePreset::Medium2),
            CellPlace::of(1, true, true),
            &text,
        );
        assert!(!body.bold);
        assert_ne!(body.fill, look.fill);
    }

    #[test]
    fn every_preset_gives_valid_colours() {
        let text = Color("#1F1F1F".into());
        for preset in TABLE_PRESETS {
            for place in [
                CellPlace::of(0, true, true),
                CellPlace::of(1, true, true),
                CellPlace::of(2, true, true),
            ] {
                let look = cell_look(&style(preset), place, &text);
                for color in look.fill.iter().chain(&look.text) {
                    assert!(color.is_valid(), "{preset:?} {color:?}");
                }
                for edge in look.edges.iter().flatten() {
                    assert!(edge.color.is_valid() && edge.width > 0.0);
                }
            }
        }
    }

    #[test]
    fn a_bad_colour_gives_no_look() {
        let bad = TableStyle {
            preset: TablePreset::Dark1,
            color: Color("blue".into()),
        };
        let look = cell_look(&bad, CellPlace::default(), &Color("#000000".into()));
        assert_eq!(look, CellLook::default());
    }

    fn assert_light_presets_flags(opts: TableStyleOptions, text: &Color) {
        // Light1: first_column adds right rule, last_column adds left rule, total_row adds top rule.
        let l1_first = cell_look(
            &style(TablePreset::Light1),
            CellPlace::at(1, 0, 4, 4, opts),
            text,
        );
        assert!(l1_first.bold && l1_first.edges[1].is_some());
        let l1_last = cell_look(
            &style(TablePreset::Light1),
            CellPlace::at(1, 3, 4, 4, opts),
            text,
        );
        assert!(l1_last.bold && l1_last.edges[3].is_some());
        let l1_total = cell_look(
            &style(TablePreset::Light1),
            CellPlace::at(3, 1, 4, 4, opts),
            text,
        );
        assert!(l1_total.bold && l1_total.edges[0].is_some());

        // Light2: first/last column get header fill & white bold text; total row gets bold + 2px top rule;
        // banded rows+cols compose.
        for col in [0, 3] {
            let edge_col = cell_look(
                &style(TablePreset::Light2),
                CellPlace::at(1, col, 4, 4, opts),
                text,
            );
            assert_eq!(edge_col.fill, Some(Color("#2F6FEB".into())));
            assert_eq!(edge_col.text, Some(Color("#FFFFFF".into())));
            assert!(edge_col.bold);
        }
        let l2_total = cell_look(
            &style(TablePreset::Light2),
            CellPlace::at(3, 1, 4, 4, opts),
            text,
        );
        assert!(l2_total.bold);
        assert_eq!(l2_total.edges[0].as_ref().map(|e| e.width), Some(2.0));

        let l2_band_row_only = cell_look(
            &style(TablePreset::Light2),
            CellPlace::at(2, 1, 5, 5, opts),
            text,
        );
        let l2_band_col_only = cell_look(
            &style(TablePreset::Light2),
            CellPlace::at(1, 2, 5, 5, opts),
            text,
        );
        let l2_both_bands = cell_look(
            &style(TablePreset::Light2),
            CellPlace::at(2, 2, 5, 5, opts),
            text,
        );
        assert_eq!(l2_band_row_only.fill, l2_band_col_only.fill);
        assert!(l2_band_row_only.fill.is_some());
        assert_ne!(l2_both_bands.fill, l2_band_row_only.fill);
    }

    fn assert_dark_presets_flags(opts: TableStyleOptions, text: &Color) {
        // Dark1 & Dark2: total_row, first/last column, banded_columns, and banded_rows + banded_columns.
        for preset in [TablePreset::Dark1, TablePreset::Dark2] {
            let hdr = cell_look(&style(preset), CellPlace::at(0, 1, 5, 5, opts), text);
            let tot = cell_look(&style(preset), CellPlace::at(4, 1, 5, 5, opts), text);
            assert_eq!(tot.fill, hdr.fill);
            assert_eq!(tot.text, Some(Color("#FFFFFF".into())));
            assert!(tot.bold);
            assert_eq!(tot.edges[0].as_ref().map(|e| e.width), Some(2.0));

            for col in [0, 4] {
                let edge_col = cell_look(&style(preset), CellPlace::at(1, col, 5, 5, opts), text);
                assert_eq!(edge_col.fill, hdr.fill);
                assert_eq!(edge_col.text, Some(Color("#FFFFFF".into())));
                assert!(edge_col.bold);
            }

            let plain = cell_look(&style(preset), CellPlace::at(1, 1, 5, 5, opts), text);
            let band_row_only = cell_look(&style(preset), CellPlace::at(2, 1, 5, 5, opts), text);
            let band_col_only = cell_look(&style(preset), CellPlace::at(1, 2, 5, 5, opts), text);
            let both_bands = cell_look(&style(preset), CellPlace::at(2, 2, 5, 5, opts), text);
            assert_eq!(band_row_only.fill, band_col_only.fill);
            assert_ne!(band_col_only.fill, plain.fill);
            assert_ne!(both_bands.fill, band_col_only.fill);
            assert_ne!(both_bands.fill, hdr.fill);
        }
    }

    fn assert_all_presets_valid_for_flags(opts: TableStyleOptions, text: &Color) {
        for preset in TABLE_PRESETS {
            for r in 0..4 {
                for c in 0..4 {
                    let look = cell_look(&style(preset), CellPlace::at(r, c, 4, 4, opts), text);
                    for color in look.fill.iter().chain(&look.text) {
                        assert!(color.is_valid(), "{preset:?} {color:?}");
                    }
                    for edge in look.edges.iter().flatten() {
                        assert!(edge.color.is_valid() && edge.width > 0.0);
                    }
                }
            }
        }
    }

    #[test]
    fn m92_t3_table_style_flags_light_and_dark_presets() {
        let text = Color("#1F1F1F".into());
        let opts = TableStyleOptions {
            header_row: true,
            total_row: true,
            first_column: true,
            last_column: true,
            banded_rows: true,
            banded_columns: true,
        };

        assert_light_presets_flags(opts, &text);
        assert_dark_presets_flags(opts, &text);
        assert_all_presets_valid_for_flags(opts, &text);
    }

    #[test]
    fn m92_t3_cell_place_at_handles_extreme_indices_without_overflow() {
        let opts = TableStyleOptions {
            header_row: true,
            total_row: true,
            first_column: true,
            last_column: true,
            banded_rows: true,
            banded_columns: true,
        };
        let huge = CellPlace::at(usize::MAX, usize::MAX, 1, 1, opts);
        assert!(!huge.header);
        assert!(!huge.total);
        assert!(!huge.first_col);
        assert!(!huge.last_col);

        let empty = CellPlace::at(0, 0, 0, 0, opts);
        assert!(empty.header);
        assert!(!empty.total);
        assert!(empty.first_col);
        assert!(!empty.last_col);

        let last_of_max =
            CellPlace::at(usize::MAX - 1, usize::MAX - 1, usize::MAX, usize::MAX, opts);
        assert!(last_of_max.total);
        assert!(last_of_max.last_col);
    }
}
