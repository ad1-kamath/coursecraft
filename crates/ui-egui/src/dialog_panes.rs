//! The layout of a settings window: categories at the left, one category's rows at the
//! right, both the same height whatever the category holds (`DESIGN.md`, "The Three Rules
//! of a Busy Screen"). Shared by the Player, Publish, Course Info and Theme colours windows.

use coursecraft_render::{Icon, SIZE_SMALL, icon, palette};
use egui::{Color32, Response, RichText, Ui, vec2};

use crate::dialog::DialogUi;

/// Width of the category list.
pub(crate) const CATEGORY_WIDTH: f32 = 184.0;
const CATEGORY_HEIGHT: f32 = 32.0;
/// Between two rows.
pub(crate) const ROW_GAP: f32 = 8.0;
/// Between two groups of rows, and between the panes.
const GROUP_GAP: f32 = 24.0;
/// Room the footer takes under the panes.
const FOOTER_HEIGHT: f32 = 64.0;
/// Title bar and margins around the panes.
const WINDOW_CHROME: f32 = 84.0;

/// The first size of a settings window of `width` × `height`, no larger than the screen.
pub(crate) fn window_size(ctx: &egui::Context, width: f32, height: f32) -> egui::Vec2 {
    let area = crate::dialog::dialog_area(ctx);
    vec2(
        width.min(area.width() - 24.0),
        height.min(area.height() - 24.0),
    )
}

/// The height of the panes inside `dialog`, which leaves room for the footer.
pub(crate) fn panes_height(dialog: &mut DialogUi<'_>) -> f32 {
    let area = crate::dialog::dialog_area(dialog.ui().ctx());
    (dialog.ui().available_height() - FOOTER_HEIGHT)
        .min(area.height() - WINDOW_CHROME - FOOTER_HEIGHT)
        .max(160.0)
}

/// One category of the list at the left.
pub(crate) fn category(
    ui: &mut Ui,
    picture: Icon,
    name: &str,
    selected: bool,
    enabled: bool,
) -> Response {
    let p = palette(ui.ctx());
    ui.add_enabled_ui(enabled, |ui| {
        let (rect, response) =
            ui.allocate_exact_size(vec2(CATEGORY_WIDTH, CATEGORY_HEIGHT), egui::Sense::click());
        let fill = if selected {
            p.accent.gamma_multiply(0.16)
        } else if response.hovered() && enabled {
            p.hover_raised
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 4.0, fill);
        if selected || response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                4.0,
                egui::Stroke::new(1.0, p.accent),
                egui::StrokeKind::Inside,
            );
        }
        let color = if enabled { p.text } else { p.text_disabled };
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(rect.shrink2(vec2(8.0, 4.0))),
            |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.add(egui::Label::new(icon(picture, 16.0).color(color)).selectable(false));
                    ui.add(
                        egui::Label::new(RichText::new(name).color(color))
                            .selectable(false)
                            .truncate(),
                    );
                });
            },
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, name.to_owned())
        });
        response
    })
    .inner
}

/// The category list: rows close together, over a hairline that parts it from the rows.
pub(crate) fn categories(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        vec2(CATEGORY_WIDTH, height),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(CATEGORY_WIDTH);
            ui.spacing_mut().item_spacing.y = 4.0;
            add(ui);
        },
    );
    divider(ui, height);
}

/// A hairline between two panes.
pub(crate) fn divider(ui: &mut Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, height), egui::Sense::hover());
    let color = palette(ui.ctx()).border;
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        egui::Stroke::new(1.0, color),
    );
}

/// The scrolling pane that holds one category's rows. `name` keeps each category's place.
pub(crate) fn rows(ui: &mut Ui, name: &str, width: f32, height: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        vec2(width, height),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(width);
            ui.spacing_mut().scroll.floating = false;
            egui::ScrollArea::vertical()
                .id_salt(("dialog_rows", name))
                .max_height(height)
                .min_scrolled_height(height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    #[cfg(test)]
                    crate::scroll_audit::record_scroll(
                        ui.ctx(),
                        ui.layer_id(),
                        ui.clip_rect(),
                        true,
                        true,
                    );
                    ui.spacing_mut().item_spacing.y = ROW_GAP;
                    show_fields_on_the_window(ui);
                    // Room for the scroll bar's edge.
                    ui.set_max_width((ui.available_width() - 8.0).max(200.0));
                    add(ui);
                    ui.add_space(ROW_GAP);
                });
        },
    );
}

/// Give the text fields the button fill where the window and the fields have the same
/// colour (the light mode), so an empty field can be seen.
fn show_fields_on_the_window(ui: &mut Ui) {
    let p = palette(ui.ctx());
    if p.raised == p.input {
        let fill = ui.visuals().widgets.inactive.weak_bg_fill;
        ui.visuals_mut().text_edit_bg_color = Some(fill);
    }
}

/// The heading of the first group in a pane.
pub(crate) fn heading(ui: &mut Ui, title: &str) {
    ui.strong(title);
}

/// The heading of a further group, with the space that parts it from the one above.
pub(crate) fn group(ui: &mut Ui, title: &str) {
    ui.add_space(GROUP_GAP - ROW_GAP);
    heading(ui, title);
}

/// Small text under the control it explains.
pub(crate) fn help(ui: &mut Ui, text: &str) {
    ui.add_space(-ROW_GAP * 0.5);
    intro(ui, text);
}

/// Small text that opens a pane, above its first row.
pub(crate) fn intro(ui: &mut Ui, text: &str) {
    let color = palette(ui.ctx()).text_secondary;
    ui.label(RichText::new(text).size(SIZE_SMALL).color(color));
}
