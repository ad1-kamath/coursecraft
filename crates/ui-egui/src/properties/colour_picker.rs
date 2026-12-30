//! The inside of a colour popup.
//!
//! What an author uses most comes first: the course's theme colours, the recent ones, a
//! hex value and the opacity. The spectrum and the channel values fold under More colours.

use super::{palette_colors_id, recent_colors, swatch_row, theme_colors_id};
use coursecraft_course::Color;
use coursecraft_render::{Icon, parse_color};
use egui::ecolor::{hsv_from_rgb, rgb_from_hsv};
use egui::{
    Color32, CornerRadius, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextEdit,
    Ui, pos2, vec2,
};

/// Width of the popup's content: the twelve theme colours in one row.
const PICKER_WIDTH: f32 = 262.0;
const SPECTRUM_HEIGHT: f32 = 130.0;
const HUE_HEIGHT: f32 = 16.0;

/// The colour being edited, with its red, green and blue kept at any opacity.
type Rgba = [u8; 4];

/// The inside of a colour popup. Shared by [`super::color_swatch_picker`] and the ribbon's
/// colour menus. Returns true when a swatch was picked. Dragging in the spectrum, a typed
/// value and the opacity write `color_hex` and set `pending`; the choice is finished once
/// the pointer is released. The eyedropper closes the popup; its pick arrives through
/// `eyedropper::take_pending(field_key)` on a later frame.
pub(crate) fn color_picker_body(
    ui: &mut Ui,
    color_hex: &mut String,
    parsed: Option<Color32>,
    id_salt: egui::Id,
    field_key: &str,
    pending: &mut bool,
) -> bool {
    let mut swatch_picked = false;
    let max_h = (ui.ctx().content_rect().height() - 24.0).max(160.0);
    egui::ScrollArea::vertical()
        .id_salt((id_salt, "color_picker_scroll"))
        .max_height(max_h)
        // Without this the popup keeps the height it had before More colours opened.
        .min_scrolled_height(max_h)
        .auto_shrink([true, true])
        .show(ui, |ui| {
            ui.set_width(PICKER_WIDTH);
            show_fields_on_the_popup(ui);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if let Some(hex) = swatches(ui) {
                *color_hex = hex;
                *pending = true;
                swatch_picked = true;
            }
            // "No fill" and an empty field have no colour to start from.
            let current = rgba_of(color_hex, parsed);
            let mut rgba = current.unwrap_or([255, 255, 255, 255]);
            let before = rgba;
            hex_row(ui, &mut rgba, current.is_some(), id_salt, field_key);
            opacity_row(ui, &mut rgba[3]);
            if more_colours_toggle(ui) {
                let rgb_before = [rgba[0], rgba[1], rgba[2]];
                spectrum(ui, &mut rgba, id_salt);
                channel_row(ui, &mut rgba);
                // A colour chosen while the old one was invisible would stay invisible.
                if rgba[3] == 0 && [rgba[0], rgba[1], rgba[2]] != rgb_before {
                    rgba[3] = 255;
                }
            }
            if rgba != before {
                *color_hex = hex_of(rgba);
                *pending = true;
            }
        });
    swatch_picked
}

/// Give the hex field and the slider track the button fill where the popup and the fields
/// have the same colour (the light mode), so both can be seen.
fn show_fields_on_the_popup(ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    if p.raised == p.input {
        let fill = ui.visuals().widgets.inactive.weak_bg_fill;
        let visuals = ui.visuals_mut();
        visuals.text_edit_bg_color = Some(fill);
        visuals.widgets.inactive.bg_fill = fill;
    }
}

/// The theme's colours, the course's own palette and the recent colours.
fn swatches(ui: &mut Ui) -> Option<String> {
    let stored = |ui: &Ui, id: egui::Id| -> Vec<(String, String)> {
        ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default()
    };
    let recent: Vec<(String, String)> = recent_colors(ui.ctx())
        .into_iter()
        .map(|hex| (hex.clone(), hex))
        .collect();
    let theme = stored(ui, theme_colors_id());
    let palette = stored(ui, palette_colors_id());
    let mut picked = None;
    for (title, colours) in [("Theme", theme), ("Palette", palette), ("Recent", recent)] {
        picked = swatch_row(ui, title, &colours).or(picked);
    }
    picked
}

/// Red, green, blue and opacity of a stored colour. A hex value is read directly: a
/// [`Color32`] loses the colour of a nearly transparent value.
fn rgba_of(hex: &str, parsed: Option<Color32>) -> Option<Rgba> {
    let digits = hex.trim().trim_start_matches('#');
    if matches!(digits.len(), 6 | 8) && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        let byte = |at: usize| {
            digits
                .get(at..at + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        };
        return Some([byte(0)?, byte(2)?, byte(4)?, byte(6).unwrap_or(255)]);
    }
    parsed.map(|c| c.to_srgba_unmultiplied())
}

fn hex_of([r, g, b, a]: Rgba) -> String {
    if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}

/// The colour a typed value stands for, with or without `#`. Six digits keep the opacity.
fn typed_colour(text: &str, opacity: u8) -> Option<Rgba> {
    let digits = text.trim().trim_start_matches('#');
    let hex = format!("#{digits}");
    let colour = parse_color(&Color(hex.clone()))?;
    let [r, g, b, a] = rgba_of(&hex, Some(colour))?;
    let kept = if opacity == 0 { 255 } else { opacity };
    Some([r, g, b, if digits.len() == 8 { a } else { kept }])
}

fn hex_row(ui: &mut Ui, rgba: &mut Rgba, has_colour: bool, id_salt: egui::Id, field_key: &str) {
    let text_id = id_salt.with("hex_text");
    ui.horizontal(|ui| {
        let label = field_label(ui, tl!("Hex"));
        let [r, g, b, _] = *rgba;
        let stored = if has_colour {
            format!("#{r:02X}{g:02X}{b:02X}")
        } else {
            String::new()
        };
        let mut text = ui
            .data(|d| d.get_temp::<String>(text_id))
            .unwrap_or_else(|| stored.clone());
        let invalid = !text.is_empty() && typed_colour(&text, rgba[3]).is_none();
        let mut field = TextEdit::singleline(&mut text)
            .id(id_salt.with("hex_field"))
            .desired_width(74.0)
            .align(egui::Align2::LEFT_CENTER)
            .hint_text("#RRGGBB");
        if invalid {
            field = field.text_color(coursecraft_render::palette(ui.ctx()).danger);
        }
        let field = crate::widgets::text_field(ui, field).labelled_by(label.id);
        if field.lost_focus() {
            let cancelled = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if !cancelled
                && text != stored
                && let Some(colour) = typed_colour(&text, rgba[3])
            {
                *rgba = colour;
            }
            ui.data_mut(|d| d.remove::<String>(text_id));
        } else if field.has_focus() {
            ui.data_mut(|d| d.insert_temp(text_id, text));
        }
        let tip = tl!("Pick a colour from anywhere in the window (Esc cancels)");
        // A longer translation leaves room for the icon alone.
        let name_w = text_width(ui, tl!("Eyedropper")) + 40.0;
        let eyedropper = if ui.available_width() >= name_w {
            ui.button(coursecraft_render::icon_text(
                Icon::Target,
                tl!("Eyedropper"),
            ))
            .on_hover_text(tip)
        } else {
            crate::widgets::icon_button(ui, Icon::Target, tip)
        };
        if eyedropper.clicked() {
            ui.close();
            crate::eyedropper::start_pick(ui.ctx(), field_key.to_owned());
        }
    });
}

fn text_width(ui: &Ui, text: &str) -> f32 {
    egui::WidgetText::from(text)
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        )
        .size()
        .x
}

/// A row's label, as wide as the widest one, so that the fields line up.
fn field_label(ui: &mut Ui, text: &str) -> Response {
    let width = text_width(ui, tl!("Hex")).max(text_width(ui, tl!("Opacity")));
    let height = ui.spacing().interact_size.y;
    ui.allocate_ui_with_layout(vec2(width, height), crate::i18n::row_layout(), |ui| {
        ui.set_min_width(width);
        ui.label(text)
    })
    .inner
}

fn opacity_row(ui: &mut Ui, alpha: &mut u8) {
    ui.horizontal(|ui| {
        let label = field_label(ui, tl!("Opacity"));
        let shown = (f32::from(*alpha) / 2.55).round();
        let mut percent = shown;
        ui.spacing_mut().slider_width = 110.0;
        crate::widgets::with_slider_rail(ui, |ui| {
            ui.add(
                egui::Slider::new(&mut percent, 0.0..=100.0)
                    .step_by(1.0)
                    .fixed_decimals(0)
                    .suffix("%")
                    .update_while_editing(false),
            )
        })
        .labelled_by(label.id);
        if (percent - shown).abs() > 0.01 {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let byte = (percent.clamp(0.0, 100.0) * 2.55).round() as u8;
            *alpha = byte;
        }
    });
}

/// The More colours line. Returns whether the part under it is open; every picker keeps
/// the author's last choice.
fn more_colours_toggle(ui: &mut Ui) -> bool {
    let open_id = egui::Id::unique("coursecraft_more_colours");
    let mut open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    let caret = if open {
        Icon::CaretDown
    } else {
        crate::i18n::mirror_icon(Icon::CaretRight)
    };
    let response = ui.add(
        egui::Button::new(coursecraft_render::icon_text(caret, tl!("More colours"))).frame(false),
    );
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("More colours")));
    if response.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(open_id, open));
    }
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_expanded(open));
    open
}

fn channel_row(ui: &mut Ui, rgba: &mut Rgba) {
    ui.horizontal(|ui| {
        let [r, g, b, _] = rgba;
        for (value, prefix, name) in [
            (r, "R ", tl!("Red")),
            (g, "G ", tl!("Green")),
            (b, "B ", tl!("Blue")),
        ] {
            ui.add(
                egui::DragValue::new(value)
                    .speed(0.5)
                    .prefix(prefix)
                    .update_while_editing(false),
            )
            .on_hover_text(name);
        }
    });
}

fn unit(byte: u8) -> f32 {
    f32::from(byte) / 255.0
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn rgb_bytes((h, s, v): (f32, f32, f32)) -> [u8; 3] {
    rgb_from_hsv((h, s, v)).map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// Saturation and brightness in a square, hue in a strip under it.
fn spectrum(ui: &mut Ui, rgba: &mut Rgba, id_salt: egui::Id) {
    // Grey has no hue and black no saturation: keep the ones the author last chose.
    let kept_id = id_salt.with("hsv");
    let rgb = [rgba[0], rgba[1], rgba[2]];
    let (mut h, mut s, mut v) = ui
        .data(|d| d.get_temp::<([u8; 3], (f32, f32, f32))>(kept_id))
        .filter(|(of, _)| *of == rgb)
        .map_or_else(|| hsv_from_rgb(rgb.map(unit)), |(_, hsv)| hsv);

    let width = ui.available_width();
    let (square, square_resp) =
        ui.allocate_exact_size(vec2(width, SPECTRUM_HEIGHT), Sense::click_and_drag());
    let (strip, strip_resp) =
        ui.allocate_exact_size(vec2(width, HUE_HEIGHT), Sense::click_and_drag());
    let mut changed = false;
    if let Some(at) = dragged_to(&square_resp, square) {
        (s, v) = (at.x, 1.0 - at.y);
        changed = true;
    }
    if let Some(at) = dragged_to(&strip_resp, strip) {
        // The strip's right end is the red of its left end; stay on this side of it.
        h = at.x.min(0.999);
        changed = true;
    }
    for (resp, name) in [
        (&square_resp, tl!("Saturation and brightness")),
        (&strip_resp, tl!("Hue")),
    ] {
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ColorWell, true, name));
    }
    if changed {
        let rgb = rgb_bytes((h, s, v));
        *rgba = [rgb[0], rgb[1], rgb[2], rgba[3]];
        ui.data_mut(|d| d.insert_temp(kept_id, (rgb, (h, s, v))));
    }

    let p = coursecraft_render::palette(ui.ctx());
    let opaque = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
    let painter = ui.painter();
    let hue = opaque(rgb_bytes((h, 1.0, 1.0)));
    let clear = Color32::TRANSPARENT;
    gradient(painter, square, [Color32::WHITE, hue, hue, Color32::WHITE]);
    gradient(
        painter,
        square,
        [clear, clear, Color32::BLACK, Color32::BLACK],
    );
    #[allow(clippy::cast_precision_loss)]
    for sixth in 0..6u8 {
        let (from, to) = (f32::from(sixth) / 6.0, f32::from(sixth + 1) / 6.0);
        let part = Rect::from_x_y_ranges(
            egui::lerp(strip.x_range(), from)..=egui::lerp(strip.x_range(), to),
            strip.y_range(),
        );
        let (left, right) = (
            opaque(rgb_bytes((from, 1.0, 1.0))),
            opaque(rgb_bytes((to % 1.0, 1.0, 1.0))),
        );
        gradient(painter, part, [left, right, right, left]);
    }
    for rect in [square, strip] {
        painter.rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, p.border_strong),
            StrokeKind::Outside,
        );
    }
    let at = pos2(
        egui::lerp(square.x_range(), s),
        egui::lerp(square.y_range(), 1.0 - v),
    );
    handle(painter, at, 5.0, opaque(rgb_bytes((h, s, v))));
    let at = pos2(egui::lerp(strip.x_range(), h), strip.center().y);
    handle(painter, at, 6.0, hue);
}

/// Where in `rect` the pointer is while it drags or clicks there, from 0 to 1 on each axis.
fn dragged_to(response: &Response, rect: Rect) -> Option<Pos2> {
    if !response.dragged() && !response.clicked() && !response.is_pointer_button_down_on() {
        return None;
    }
    let at = response.interact_pointer_pos()?;
    Some(pos2(
        egui::remap_clamp(at.x, rect.x_range(), 0.0..=1.0),
        egui::remap_clamp(at.y, rect.y_range(), 0.0..=1.0),
    ))
}

/// Fill `rect` between the colours of its corners, clockwise from the top left.
fn gradient(painter: &egui::Painter, rect: Rect, corners: [Color32; 4]) {
    let mut mesh = Mesh::default();
    let points = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    for (point, colour) in points.into_iter().zip(corners) {
        mesh.colored_vertex(point, colour);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// A round handle that shows on any colour.
fn handle(painter: &egui::Painter, at: Pos2, radius: f32, fill: Color32) {
    painter.circle(at, radius, fill, Stroke::new(2.0, Color32::WHITE));
    painter.circle_stroke(at, radius + 1.5, Stroke::new(1.0, Color32::BLACK));
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::test_harness::TestHarness;
    use egui::{Key, Modifiers};

    const COURSE_JSON: &str = include_str!("../../../../examples/hello-course/course.json");

    #[test]
    fn typed_colours_need_no_hash_and_keep_the_opacity() {
        assert_eq!(typed_colour("32a852", 128), Some([0x32, 0xA8, 0x52, 128]));
        assert_eq!(
            typed_colour(" #32A85240 ", 128),
            Some([0x32, 0xA8, 0x52, 0x40])
        );
        assert_eq!(typed_colour("32a852", 0), Some([0x32, 0xA8, 0x52, 255]));
        assert_eq!(typed_colour("not a colour", 255), None);
        assert_eq!(typed_colour("", 255), None);
    }

    #[test]
    fn a_nearly_transparent_colour_keeps_its_hue() {
        assert_eq!(hex_of(rgba_of("#12A85201", None).unwrap()), "#12A85201");
        assert_eq!(hex_of(rgba_of("#12A85200", None).unwrap()), "#12A85200");
    }

    fn open_picker() -> TestHarness {
        let course = coursecraft_course::Course::from_json(COURSE_JSON).unwrap();
        let mut h = TestHarness::new(course);
        h.editor.selection.slide = "s-intro".into();
        h.editor.selection.object = Some("btn-start".into());
        h.idle_frame();
        let field = h.editor.ui.properties.color_rect.expect("colour field");
        h.click_at(pos2(field.left() - 15.0, field.center().y));
        h.idle_frame();
        h
    }

    /// Replace the text of the picker's hex field, without Enter.
    fn type_hex(h: &mut TestHarness, text: &str) {
        let hex = h.find_text_last("Hex").expect("Hex");
        h.click_at(hex + vec2(70.0, 0.0));
        h.press(Key::A, Modifiers::COMMAND);
        h.type_text(text);
        h.idle_frame();
    }

    fn fill(h: &TestHarness) -> String {
        let slide = h.editor.session.course.slide("s-intro").unwrap();
        match &slide.object("btn-start").unwrap().0.kind {
            coursecraft_course::ObjectKind::Button { fill, .. } => fill.0.clone(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn theme_colours_come_first_in_one_row_and_the_spectrum_is_folded() {
        let mut h = open_picker();
        let theme = h.find_text("Theme").expect("Theme");
        let hex = h.find_text_last("Hex").expect("Hex");
        let opacity = h.find_text_last("Opacity").expect("Opacity");
        assert!(theme.y < hex.y && hex.y < opacity.y);
        assert!(h.find_text("R ").is_none() && h.find_text("U8").is_none());
        let swatches: Vec<Rect> = h
            .last_widgets
            .iter()
            .filter(|w| {
                w.label.as_deref().is_some_and(|l| l.contains(" (#"))
                    && w.bounds.center().y > theme.y
                    && w.bounds.center().y < hex.y
            })
            .map(|w| w.bounds)
            .collect();
        assert_eq!(swatches.len(), 12, "{swatches:?}");
        assert!(
            swatches
                .iter()
                .all(|r| (r.top() - swatches[0].top()).abs() < 0.5),
            "{swatches:?}"
        );
        let more = h
            .find_text_containing("More colours")
            .expect("More colours");
        h.click_at(more);
        h.idle_frame();
        assert!(h.find_text_containing("R ").is_some());
        assert!(h.find_text("U8").is_none(), "no colour-space switch");
    }

    #[test]
    fn a_typed_hex_value_is_one_undo_step() {
        let mut h = open_picker();
        let undo = h.editor.session.undo_len();
        type_hex(&mut h, "12a852");
        assert_eq!(h.editor.session.undo_len(), undo, "nothing while typing");
        h.press(Key::Enter, Modifiers::NONE);
        h.idle_frame();
        assert_eq!(fill(&h), "#12A852");
        assert_eq!(h.editor.session.undo_len(), undo + 1);
    }

    #[test]
    fn escape_in_the_hex_field_changes_nothing() {
        let mut h = open_picker();
        let undo = h.editor.session.undo_len();
        let before = fill(&h);
        type_hex(&mut h, "12a852");
        h.press(Key::Escape, Modifiers::NONE);
        h.idle_frame();
        assert_eq!(fill(&h), before);
        assert_eq!(h.editor.session.undo_len(), undo);
    }
}
