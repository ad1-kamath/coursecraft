//! Outline of unselected checkboxes and radio buttons.
//!
//! egui draws an unselected checkbox or radio button as a fill with the `inactive` widget
//! outline. The field fill hardly differs from a panel, so without an outline the control
//! cannot be seen. The same `inactive` outline would also frame every button, value field
//! and text field at rest, so the providers below leave it out of those.

use egui::theme::{DefaultStyle, StyleProvider};
use egui::widget_style::{ButtonStyle, CheckboxStyle, StyleArgs, TextEditStyle, WidgetState};
use egui::{Frame, Stroke, Visuals};

use crate::design::{Palette, ThemeMode};

/// Outline of an unselected checkbox or radio button: at least 3:1 on every surface.
#[must_use]
pub const fn toggle_outline(palette: &Palette) -> Stroke {
    Stroke {
        width: 1.0,
        color: palette.text_tertiary,
    }
}

fn outline_of(visuals: &Visuals) -> Stroke {
    toggle_outline(&Palette::for_mode(if visuals.dark_mode {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    }))
}

/// Give radio buttons their outline back where a style removed or changed it.
pub fn outline_toggles(visuals: &mut Visuals) {
    visuals.widgets.inactive.bg_stroke = outline_of(visuals);
}

/// egui's menu style, with the outline of radio buttons kept. Submenus inherit it.
pub fn menu_style(style: &mut egui::Style) {
    egui::containers::menu::menu_style(style);
    outline_toggles(&mut style.visuals);
}

/// The default widget looks, with the toggle outline on toggles only.
struct ToggleOutlineStyle;

/// Use the toggle outline on every widget of `ctx`.
pub(crate) fn register(ctx: &egui::Context) {
    ctx.add_widget_theme::<ButtonStyle>(ToggleOutlineStyle);
    ctx.add_widget_theme::<TextEditStyle>(ToggleOutlineStyle);
    ctx.add_widget_theme::<CheckboxStyle>(ToggleOutlineStyle);
}

/// Take the toggle outline off a frame; its width goes back to the padding.
fn without_toggle_outline(frame: Frame, visuals: &Visuals) -> Frame {
    if frame.stroke == outline_of(visuals) {
        frame.apply_stroke_and_expansion_without_layout_shift(Stroke::NONE, 0.0)
    } else {
        frame
    }
}

impl StyleProvider<ButtonStyle> for ToggleOutlineStyle {
    fn style(&mut self, args: &StyleArgs<'_>) -> ButtonStyle {
        let mut style: ButtonStyle = DefaultStyle.style(args);
        let layout = &mut style.atom_layout;
        layout.frame = without_toggle_outline(layout.frame, &args.style.visuals);
        style
    }
}

impl StyleProvider<TextEditStyle> for ToggleOutlineStyle {
    fn style(&mut self, args: &StyleArgs<'_>) -> TextEditStyle {
        let mut style: TextEditStyle = DefaultStyle.style(args);
        let layout = &mut style.atom_layout;
        layout.frame = without_toggle_outline(layout.frame, &args.style.visuals);
        style
    }
}

impl StyleProvider<CheckboxStyle> for ToggleOutlineStyle {
    fn style(&mut self, args: &StyleArgs<'_>) -> CheckboxStyle {
        let mut style: CheckboxStyle = DefaultStyle.style(args);
        // Pressed and focused boxes keep the accent ring. Menus remove every outline,
        // so the box sets its own.
        if args.state != WidgetState::Active || style.checkbox_frame.stroke == Stroke::NONE {
            style.checkbox_frame.stroke = outline_of(&args.style.visuals);
        }
        style
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::design::{apply_style, contrast_ratio};
    use egui::{Shape, vec2};

    #[test]
    fn unselected_toggles_reach_three_to_one_on_every_surface() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let p = Palette::for_mode(mode);
            for (name, surface) in [("panel", p.panel), ("raised", p.raised), ("app", p.app)] {
                let ratio = contrast_ratio(toggle_outline(&p).color, surface);
                assert!(ratio >= 3.0, "{name}: {ratio:.2} ({mode:?})");
            }
        }
    }

    /// The outlines of the shapes `content` paints at rest.
    fn strokes(mode: ThemeMode, content: impl Fn(&mut egui::Ui)) -> Vec<Stroke> {
        fn collect(shape: &Shape, out: &mut Vec<Stroke>) {
            match shape {
                Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
                Shape::Rect(r) => out.push(r.stroke),
                Shape::Circle(c) => out.push(c.stroke),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        apply_style(&ctx, mode);
        let mut out = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(400.0, 300.0),
                )),
                system_theme: Some(match mode {
                    ThemeMode::Dark => egui::Theme::Dark,
                    ThemeMode::Light => egui::Theme::Light,
                }),
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| content(ui));
            out.clear();
            for clipped in &output.shapes {
                collect(&clipped.shape, &mut out);
            }
            output.drop_without_applying_deltas();
        }
        out.retain(|s| *s != Stroke::NONE);
        out
    }

    #[test]
    fn checkboxes_and_radios_draw_the_outline_also_in_menus() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let outline = toggle_outline(&Palette::for_mode(mode));
            for menu in [false, true] {
                let drawn = strokes(mode, |ui| {
                    if menu {
                        menu_style(ui.style_mut());
                    }
                    ui.checkbox(&mut false, "a");
                    let _ = ui.radio(false, "b");
                });
                assert_eq!(drawn, vec![outline, outline], "{mode:?} menu {menu}");
            }
            // A plain egui menu still outlines its checkboxes.
            let drawn = strokes(mode, |ui| {
                egui::containers::menu::menu_style(ui.style_mut());
                ui.checkbox(&mut false, "a");
            });
            assert_eq!(drawn, vec![outline], "{mode:?}");
        }
    }

    #[test]
    fn buttons_and_fields_do_not_grow_an_outline() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let drawn = strokes(mode, |ui| {
                let _ = ui.button("a");
                let _ = ui.selectable_label(true, "b");
                ui.add(egui::DragValue::new(&mut 1.0));
                ui.text_edit_singleline(&mut String::from("c"));
                egui::ComboBox::from_id_salt("d")
                    .selected_text("d")
                    .show_ui(ui, |_| {});
            });
            assert_eq!(drawn, Vec::<Stroke>::new(), "{mode:?}");
        }
    }
}
