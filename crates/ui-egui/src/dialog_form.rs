//! The form rows every dialog uses: section headings, label and field columns that line up from
//! top to bottom, help text and checkbox rows.
//!
//! The spaces are those of `DESIGN.md`, "Well spaced": 8 between rows, 24 between groups, 4
//! from a field to its help text. [`crate::dialog::Dialog`] sets the row gap for its body.

use coursecraft_render::{CONTROL_COMPACT, SPACE_LG, SPACE_MD, SPACE_SM};
use egui::{Response, RichText, Ui, pos2, vec2};

/// Space between two rows of a form.
pub const ROW_GAP: f32 = 8.0;
/// Space between two groups of rows. No line is needed.
pub const GROUP_GAP: f32 = 24.0;

/// The heading of a group of rows: bold, with [`GROUP_GAP`] above it unless it comes first.
pub fn section(ui: &mut Ui, title: &str) {
    if ui.min_rect().height() > 1.0 {
        ui.add_space((GROUP_GAP - ui.spacing().item_spacing.y).max(0.0));
    }
    let color = coursecraft_render::palette(ui.ctx()).text;
    ui.label(
        RichText::new(title)
            .text_style(egui::TextStyle::Name("body_strong".into()))
            .color(color),
    );
}

/// Split the body of a large dialog into two equal columns: the settings at the start edge, what
/// they lead to (a preview, the less used settings) at the end edge.
pub fn two_columns<R>(ui: &mut Ui, columns: impl FnOnce(&mut Ui, &mut Ui) -> R) -> R {
    let gap = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = GROUP_GAP;
    let rtl = crate::i18n::is_rtl();
    ui.columns_const(|[first, second]| {
        first.spacing_mut().item_spacing.x = gap;
        second.spacing_mut().item_spacing.x = gap;
        if rtl {
            crate::i18n::column(second, |second| {
                crate::i18n::column(first, |first| columns(second, first)).inner
            })
            .inner
        } else {
            columns(first, second)
        }
    })
}

/// Small text that opens a body or a group, above its first row.
pub fn intro(ui: &mut Ui, text: &str) {
    let color = coursecraft_render::palette(ui.ctx()).text_secondary;
    ui.add(egui::Label::new(RichText::new(text).small().color(color)).wrap());
}

/// Help text under the control drawn just before it, at the left edge.
pub fn help(ui: &mut Ui, text: &str) {
    indented_help(ui, 0.0, text);
}

fn indented_help(ui: &mut Ui, indent: f32, text: &str) {
    let gap = ui.spacing().item_spacing.y;
    // Pull the text up to its control: the row gap is for the next control.
    ui.add_space(SPACE_SM - gap);
    let color = coursecraft_render::palette(ui.ctx()).text_secondary;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.spacing_mut().interact_size.y = 0.0;
        ui.add_space(indent);
        let width = ui.available_width().max(20.0);
        ui.allocate_ui_with_layout(vec2(width, 0.0), crate::i18n::column_layout(), |ui| {
            ui.set_max_width(width);
            ui.add(egui::Label::new(RichText::new(text).small().color(color)).wrap());
        });
    });
}

/// A checkbox on a row of its own.
pub fn check_row(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    crate::widgets::checkbox(ui, value, label)
}

/// Help text under a checkbox, starting where the checkbox text starts.
pub fn check_help(ui: &mut Ui, text: &str) {
    let indent = ui.spacing().icon_width + ui.spacing().icon_spacing;
    indented_help(ui, indent, text);
}

/// A label column and a field column.
///
/// The label column is as wide as the widest label of this form, measured with the real font,
/// so every field starts at the same x. [`Form::row`] hands the field the width left to the
/// dialog's right edge; a field that fills it ends at the same right edge as the rest. A field
/// meant to be short (a number, a pick list) takes less, and still starts at the same x.
#[derive(Debug, Clone, Copy)]
pub struct Form {
    label_width: f32,
}

impl Form {
    /// Gap between the label column and the fields.
    pub const LABEL_GAP: f32 = SPACE_LG;

    /// A form whose label column fits every one of `labels`. Give it the labels of the whole
    /// dialog, so the fields line up across its groups.
    #[must_use]
    pub fn new(ui: &Ui, labels: &[&str]) -> Self {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let widest = labels
            .iter()
            .map(|label| {
                ui.painter()
                    .layout_no_wrap((*label).to_owned(), font.clone(), egui::Color32::WHITE)
                    .size()
                    .x
            })
            .fold(0.0_f32, f32::max);
        Self {
            label_width: widest.ceil(),
        }
    }

    /// The width of the label column (without the gap).
    #[must_use]
    pub fn label_width(&self) -> f32 {
        self.label_width
    }

    /// One row: `label` in the label column, then `field`, which is given the width left to
    /// the end edge.
    pub fn row<R>(&self, ui: &mut Ui, label: &str, field: impl FnOnce(&mut Ui, f32) -> R) -> R {
        ui.horizontal(|ui| {
            self.label(ui, label);
            let width = ui.available_width().max(60.0);
            field(ui, width)
        })
        .inner
    }

    /// A row whose field is taller than one line (a text box, a list): the label stays at the
    /// top.
    pub fn row_top<R>(&self, ui: &mut Ui, label: &str, field: impl FnOnce(&mut Ui, f32) -> R) -> R {
        ui.horizontal_top(|ui| {
            self.label(ui, label);
            let width = ui.available_width().max(60.0);
            ui.with_layout(crate::i18n::column_layout(), |ui| field(ui, width))
                .inner
        })
        .inner
    }

    /// Help text under the field of the row before.
    pub fn help(&self, ui: &mut Ui, text: &str) {
        indented_help(ui, self.label_width + Self::LABEL_GAP, text);
    }

    fn label(&self, ui: &mut Ui, label: &str) {
        let gap = ui.spacing().item_spacing.x;
        ui.spacing_mut().item_spacing.x = Self::LABEL_GAP;
        let (rect, _) = ui.allocate_exact_size(
            vec2(self.label_width, CONTROL_COMPACT),
            egui::Sense::hover(),
        );
        if ui.is_rect_visible(rect) {
            let color = coursecraft_render::palette(ui.ctx()).text_secondary;
            let font = egui::TextStyle::Body.resolve(ui.style());
            let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
            let x = if crate::i18n::is_rtl() {
                rect.max.x - galley.size().x
            } else {
                rect.min.x
            };
            ui.painter().galley(
                pos2(x, rect.center().y - galley.size().y * 0.5),
                galley,
                color,
            );
        }
        ui.spacing_mut().item_spacing.x = gap.max(SPACE_MD);
    }
}
