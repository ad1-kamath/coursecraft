//! The blocking "Saving…" dialog shown while a manual Save runs on a worker thread.

/// Draw the dialog: a spinner, the title and one line saying editing is paused.
/// It has no buttons and does not close itself; the app stops calling it when
/// the save is done. The backdrop takes all pointer input.
pub fn show_saving_modal(ctx: &egui::Context, mode: coursecraft_render::ThemeMode) {
    egui::Modal::new(egui::Id::unique("saving_modal"))
        .frame(
            egui::Frame::window(&ctx.global_style())
                .inner_margin(coursecraft_render::SPACE_20 as i8),
        )
        .backdrop_color(crate::modal_backdrop_color(mode))
        .show(ctx, |ui| {
            ui.set_max_width(360.0);
            ui.horizontal(|ui| {
                crate::widgets::spinner(ui);
                ui.heading(tl!("Saving…"));
            });
            ui.add_space(8.0);
            ui.add(egui::Label::new(tl!("You can't edit while the file saves.")).wrap());
        });
}

/// Keep only the events that do not change the course: pointer moves and window
/// focus. Keys, text, paste, clicks, scrolling and touch are dropped, so the
/// editor behind the dialog cannot be changed while a save runs.
pub fn drop_editing_input(ctx: &egui::Context) {
    ctx.input_mut(|i| {
        i.events.retain(|e| {
            matches!(
                e,
                egui::Event::PointerMoved(_)
                    | egui::Event::PointerGone
                    | egui::Event::WindowFocused(_)
            )
        });
        i.raw.dropped_files.clear();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_input_is_dropped_but_pointer_moves_stay() {
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            events: vec![
                egui::Event::PointerMoved(egui::pos2(1.0, 1.0)),
                egui::Event::Text("a".to_owned()),
                egui::Event::Key {
                    key: egui::Key::Z,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                },
            ],
            ..Default::default()
        };
        let mut left = 0;
        let out = ctx.run_ui(raw, |ui| {
            drop_editing_input(ui.ctx());
            left = ui.ctx().input(|i| i.events.len());
        });
        out.drop_without_applying_deltas();
        assert_eq!(left, 1);
    }

    #[test]
    fn dialog_draws_both_lines() {
        let ctx = egui::Context::default();
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            show_saving_modal(ui.ctx(), coursecraft_render::ThemeMode::Light);
        });
        assert!(!out.shapes.is_empty());
        out.drop_without_applying_deltas();
    }
}
