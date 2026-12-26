//! Insert › Table ▾: a grid to pick how many rows and columns the new table has.

use egui::{Key, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::Editor;

/// The largest table the grid offers.
pub const MAX_ROWS: usize = 8;
pub const MAX_COLUMNS: usize = 10;
const CELL: f32 = 18.0;
const GAP: f32 = 3.0;

/// The size a key moves the choice to, from `(rows, columns)`.
fn stepped((rows, columns): (usize, usize), key: Key) -> (usize, usize) {
    match key {
        Key::ArrowDown => ((rows + 1).min(MAX_ROWS), columns),
        Key::ArrowUp => (rows.saturating_sub(1).max(1), columns),
        Key::ArrowRight => (rows, (columns + 1).min(MAX_COLUMNS)),
        Key::ArrowLeft => (rows, columns.saturating_sub(1).max(1)),
        _ => (rows, columns),
    }
}

/// The size under a point `(x, y)` from the grid's corner.
fn size_at(x: f32, y: f32) -> (usize, usize) {
    let index = |v: f32, max: usize| {
        let cell = (v.max(0.0) / (CELL + GAP)).floor() as usize;
        (cell + 1).min(max)
    };
    (index(y, MAX_ROWS), index(x, MAX_COLUMNS))
}

/// Draw the grid. A click, or Enter after the arrow keys, inserts the table.
pub fn show(editor: &mut Editor, ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    let id = egui::Id::unique("ribbon_table_grid");
    let mut size = ui
        .data(|d| d.get_temp::<(usize, usize)>(id))
        .unwrap_or((3, 3));
    let label = |(rows, columns): (usize, usize)| {
        craft_i18n::fmt(
            tl!("{rows} × {columns} table"),
            &[
                ("rows", rows.to_string().as_str()),
                ("columns", columns.to_string().as_str()),
            ],
        )
    };
    let full = vec2(
        MAX_COLUMNS as f32 * (CELL + GAP) - GAP,
        MAX_ROWS as f32 * (CELL + GAP) - GAP,
    );
    let heading = ui.label("");
    let (rect, resp) = ui.allocate_exact_size(full, Sense::click());
    let opened = !ui.data(|d| d.get_temp::<bool>(id.with("open")).unwrap_or(false));
    if opened {
        resp.request_focus();
        ui.data_mut(|d| d.insert_temp(id.with("open"), true));
    }
    if resp.has_focus() {
        // The arrow keys choose here instead of moving the focus.
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                resp.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            );
        });
        for key in [
            Key::ArrowUp,
            Key::ArrowDown,
            Key::ArrowLeft,
            Key::ArrowRight,
        ] {
            if ui.input(|i| i.key_pressed(key)) {
                size = stepped(size, key);
            }
        }
    }
    if let Some(at) = resp.hover_pos() {
        size = size_at(at.x - rect.min.x, at.y - rect.min.y);
    }
    let name = label(size);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    ui.painter().text(
        heading.rect.left_center(),
        egui::Align2::LEFT_CENTER,
        &name,
        egui::FontId::proportional(coursecraft_render::SIZE_BODY),
        p.text,
    );
    for row in 0..MAX_ROWS {
        for column in 0..MAX_COLUMNS {
            let cell = Rect::from_min_size(
                pos2(
                    rect.min.x + column as f32 * (CELL + GAP),
                    rect.min.y + row as f32 * (CELL + GAP),
                ),
                vec2(CELL, CELL),
            );
            let on = row < size.0 && column < size.1;
            let (fill, border) = if on {
                (p.accent_subtle, p.accent)
            } else {
                (p.input, p.border)
            };
            ui.painter()
                .rect(cell, 2, fill, Stroke::new(1.0, border), StrokeKind::Inside);
        }
    }
    ui.data_mut(|d| d.insert_temp(id, size));
    let resp = crate::widgets::with_pointer(resp, true);
    if resp.clicked() {
        crate::toolbar::insert_table_sized(editor, size.0, size.1);
        ui.close();
    }
}

/// Forget the last choice while the menu is closed, so it opens at 3 × 3 with the focus.
pub fn closed(ctx: &egui::Context) {
    let id = egui::Id::unique("ribbon_table_grid");
    ctx.data_mut(|d| {
        d.remove::<(usize, usize)>(id);
        d.remove::<bool>(id.with("open"));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_pointer_stay_inside_the_grid() {
        assert_eq!(stepped((1, 1), Key::ArrowUp), (1, 1));
        assert_eq!(stepped((1, 1), Key::ArrowLeft), (1, 1));
        assert_eq!(stepped((3, 3), Key::ArrowDown), (4, 3));
        assert_eq!(
            stepped((MAX_ROWS, MAX_COLUMNS), Key::ArrowDown),
            (MAX_ROWS, MAX_COLUMNS)
        );
        assert_eq!(size_at(-5.0, 0.0), (1, 1));
        assert_eq!(size_at(CELL + GAP + 1.0, 1.0), (1, 2));
        assert_eq!(size_at(9999.0, 9999.0), (MAX_ROWS, MAX_COLUMNS));
    }
}
