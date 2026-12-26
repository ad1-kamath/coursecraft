//! Picture Tools › Format menus: Brightness, Contrast, Recolour, Picture Shape, Picture Border and
//! Picture Effects (docs/ui/contextual-tabs.md). Every pick is one undo step.
//! The preset tiles are drawn by the same pixel maths the picture gets
//! (`coursecraft_render::picture_adjust`), so a tile shows what the pick will do.

use coursecraft_course::{
    Glow, ObjectKind, Outline, PictureAdjust, Recolor, Reflection, Shadow, ShapeKind,
};
use coursecraft_render::palette;
use coursecraft_render::picture_adjust::{self, PixelAdjust};
use egui::{Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, vec2};
use serde_json::{Value as Json, json};

use crate::Editor;

/// The amounts the Brightness and Contrast grids offer.
pub(crate) const AMOUNTS: [f32; 5] = [-0.4, -0.2, 0.0, 0.2, 0.4];

/// Duotone colours: name and `#RRGGBB`. Our own picks, plus the course accent in the menu.
const DUOTONES: [(&str, &str); 5] = [
    ("Ocean", "#1F6FB2"),
    ("Forest", "#2F8F5B"),
    ("Berry", "#B02A6B"),
    ("Amber", "#D98A1E"),
    ("Slate", "#4B5563"),
];

/// Border colours: name and `#RRGGBB`.
pub(crate) const BORDER_COLORS: [(&str, &str); 7] = [
    ("White", "#FFFFFF"),
    ("Black", "#000000"),
    ("Grey", "#8A8F98"),
    ("Red", "#D64545"),
    ("Orange", "#E8912D"),
    ("Green", "#2F9E6B"),
    ("Blue", "#2F6FEB"),
];

pub(crate) const BORDER_WEIGHTS: [f32; 6] = [1.0, 2.0, 4.0, 6.0, 8.0, 12.0];

/// A few colours a photo might hold, for the preview stripes.
const SAMPLE: [[u8; 3]; 6] = [
    [70, 130, 210],
    [240, 200, 60],
    [90, 160, 70],
    [200, 70, 60],
    [130, 130, 130],
    [240, 240, 240],
];

/// The selected picture(s) and their style (shown from the first selected picture).
pub(crate) struct Target {
    pub(crate) slide: String,
    pub(crate) ids: Vec<String>,
    pub(crate) any_style: bool,
    any_outline: bool,
    /// Whether any selected picture has a designer frame.
    pub(crate) any_frame: bool,
    pub(crate) frame: Option<coursecraft_course::PictureFrame>,
    adjust: PictureAdjust,
    pub(crate) shape: Option<ShapeKind>,
    pub(crate) outline: Option<Outline>,
    pub(crate) shadow: Option<Shadow>,
    pub(crate) glow: Option<Glow>,
    pub(crate) reflection: Option<Reflection>,
    pub(crate) soft_edge: Option<f32>,
    pub(crate) effect_3d: Option<coursecraft_course::Effect3d>,
}

pub(crate) fn target(editor: &Editor) -> Option<Target> {
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let ids = editor.selection.ids();
    if ids.is_empty() {
        return None;
    }
    let mut first: Option<&coursecraft_course::Object> = None;
    let mut first_framed: Option<coursecraft_course::PictureFrame> = None;
    let mut any_style = false;
    let mut any_outline = false;
    for id in &ids {
        let (object, _) = slide.object(id)?;
        let ObjectKind::Image {
            frame,
            shape,
            outline,
            reflection,
            soft_edge,
            ..
        } = &object.kind
        else {
            return None;
        };
        any_outline |= outline.is_some();
        if first_framed.is_none()
            && let Some(framed) = frame
        {
            first_framed = Some(framed.clone());
        }
        // Match the fields reset by picture_gallery::cleared.
        any_style |= any_outline
            || frame.is_some()
            || shape.is_some()
            || object.shadow.is_some()
            || object.glow.is_some()
            || reflection.is_some()
            || soft_edge.is_some();
        if first.is_none() {
            first = Some(object);
        }
    }
    let object = first?;
    let ObjectKind::Image {
        adjust,
        shape,
        outline,
        reflection,
        soft_edge,
        effect_3d,
        frame,
        ..
    } = &object.kind
    else {
        return None;
    };
    let any_frame = first_framed.is_some();
    Some(Target {
        any_style,
        any_outline,
        any_frame,
        // The first framed picture's frame, so the frame controls act on
        // the selection when only a later picture is framed.
        frame: first_framed.or_else(|| frame.clone()),
        reflection: reflection.clone(),
        soft_edge: *soft_edge,
        effect_3d: effect_3d.clone(),
        slide: slide.id.clone(),
        ids,
        adjust: adjust.clone().unwrap_or_default(),
        shape: *shape,
        outline: outline.clone(),
        shadow: object.shadow.clone(),
        glow: object.glow.clone(),
    })
}

/// Run `image.set_style` on the selected pictures with `patch` merged into the parameters.
/// With several pictures selected this is one command, so one undo step for all of them.
pub(crate) fn set_style(editor: &mut Editor, t: &Target, patch: Json) {
    let mut params = if t.ids.len() == 1 {
        json!({ "slide": t.slide, "object": t.ids[0] })
    } else {
        json!({ "slide": t.slide, "objects": t.ids })
    };
    if let (Some(map), Some(extra)) = (params.as_object_mut(), patch.as_object()) {
        for (key, value) in extra {
            map.insert(key.clone(), value.clone());
        }
    }
    editor.run("image.set_style", params);
}

/// The adjustment as JSON, or `null` when it changes nothing.
fn adjust_json(adjust: &PictureAdjust) -> Json {
    if adjust.is_identity() {
        Json::Null
    } else {
        serde_json::to_value(adjust).unwrap_or(Json::Null)
    }
}

/// The engine replaces nested fields wholesale. Share one command when the
/// results agree, otherwise commit the per-picture replacements atomically.
pub(crate) fn set_property(editor: &mut Editor, t: &Target, patch: impl Fn(&ObjectKind) -> Json) {
    let Some(slide) = editor.session.course.slide(&t.slide) else {
        return;
    };
    let mut patches = Vec::with_capacity(t.ids.len());
    for id in &t.ids {
        let Some((object, _)) = slide.object(id) else {
            return;
        };
        patches.push(patch(&object.kind));
    }
    if let Some(first) = patches.first()
        && first.as_object().is_some_and(|p| !p.is_empty())
        && patches.iter().all(|p| p == first)
    {
        set_style(editor, t, first.clone());
        return;
    }
    let steps: Vec<_> = t
        .ids
        .iter()
        .zip(patches)
        .filter(|(_, patch)| patch.as_object().is_some_and(|p| !p.is_empty()))
        .map(|(id, mut params)| {
            params["slide"] = json!(t.slide);
            params["object"] = json!(id);
            ("image.set_style".to_owned(), params)
        })
        .collect();
    editor.run_batch(&steps);
}

fn set_adjust(editor: &mut Editor, t: &Target, change: impl Fn(&mut PictureAdjust)) {
    set_property(editor, t, |kind| {
        let ObjectKind::Image { adjust, .. } = kind else {
            return Json::Null;
        };
        let mut next = adjust.clone().unwrap_or_default();
        change(&mut next);
        json!({ "adjust": adjust_json(&next) })
    });
}

/// Open Properties at the section where the sliders and exact values are: Object ›
/// Picture for the adjustments, Object › Style for the border and effects.
fn options_entry(editor: &mut Editor, ui: &mut Ui, section: crate::panels::Section) {
    ui.separator();
    if ui.button(tl!("Options…")).clicked() {
        crate::panels::open_at(editor, crate::dock::Panel::Properties, Some(section));
        ui.close();
    }
}

/// A tile with six stripes showing what `adjust` does to a few colours, a label under it.
fn preview_tile(ui: &mut Ui, adjust: &PictureAdjust, label: &str, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(64.0, 54.0), Sense::click());
    let p = palette(ui.ctx());
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, CornerRadius::same(4), p.accent_subtle);
    } else if response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(4), p.hover_raised);
    }
    let strip = Rect::from_min_size(rect.min + vec2(6.0, 5.0), vec2(rect.width() - 12.0, 30.0));
    let stripe = strip.width() / SAMPLE.len() as f32;
    let pixel = PixelAdjust::from_model(adjust);
    for (index, rgb) in SAMPLE.iter().enumerate() {
        let mut px = [rgb[0], rgb[1], rgb[2], 255];
        if let Some(pixel) = &pixel {
            picture_adjust::apply(&mut px, pixel);
        }
        let x = strip.min.x + stripe * index as f32;
        painter.rect_filled(
            Rect::from_min_size(
                egui::pos2(x, strip.min.y),
                vec2(stripe + 0.5, strip.height()),
            ),
            CornerRadius::ZERO,
            Color32::from_rgb(px[0], px[1], px[2]),
        );
    }
    painter.rect_stroke(
        strip,
        CornerRadius::ZERO,
        Stroke::new(1.0, p.border_strong),
        StrokeKind::Outside,
    );
    painter.text(
        egui::pos2(rect.center().x, rect.max.y - 9.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.0),
        p.text,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.to_owned()));
    crate::widgets::with_pointer(response, true).on_hover_text(label)
}

fn percent_label(amount: f32) -> String {
    let percent = (amount * 100.0).round() as i32;
    if percent > 0 {
        format!("+{percent} %")
    } else {
        format!("{percent} %")
    }
}

fn amount_menu(editor: &mut Editor, ui: &mut Ui, brightness: bool) {
    let Some(t) = target(editor) else {
        return;
    };
    let current = if brightness {
        t.adjust.brightness
    } else {
        t.adjust.contrast
    };
    ui.horizontal(|ui| {
        for amount in AMOUNTS {
            let change = |a: &mut PictureAdjust| {
                if brightness {
                    a.brightness = amount;
                } else {
                    a.contrast = amount;
                }
            };
            let mut next = t.adjust.clone();
            change(&mut next);
            let selected = (current - amount).abs() < 0.005;
            if preview_tile(ui, &next, &percent_label(amount), selected).clicked() {
                set_adjust(editor, &t, change);
                ui.close();
            }
        }
    });
    options_entry(editor, ui, crate::panels::Section::ObjectPicture);
}

/// Brightness ▾: presets from -40 % to +40 %.
pub(crate) fn brightness_menu(editor: &mut Editor, ui: &mut Ui) {
    amount_menu(editor, ui, true);
}

/// Contrast ▾: presets from -40 % to +40 %.
pub(crate) fn contrast_menu(editor: &mut Editor, ui: &mut Ui) {
    amount_menu(editor, ui, false);
}

/// Recolour ▾: none, greyscale, sepia, faded and duotones.
pub(crate) fn recolor_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some(t) = target(editor) else {
        return;
    };
    let accent = editor.session.course.theme.accent.0.clone();
    let basic: Vec<(String, Recolor)> = vec![
        (tl!("No recolour").to_owned(), Recolor::None),
        (tl!("Greyscale").to_owned(), Recolor::Greyscale),
        (tl!("Sepia").to_owned(), Recolor::Sepia),
        (tl!("Faded").to_owned(), Recolor::Washout),
    ];
    let mut modes: Vec<(String, Recolor)> = Vec::new();
    if coursecraft_course::Color(accent.clone()).is_valid() {
        modes.push((
            tl!("Course accent").to_owned(),
            Recolor::Duotone {
                color: coursecraft_course::Color(accent),
            },
        ));
    }
    for (name, hex) in DUOTONES {
        modes.push((
            tl!(name).to_owned(),
            Recolor::Duotone {
                color: coursecraft_course::Color(hex.to_owned()),
            },
        ));
    }
    ui.set_max_width(64.0 * 5.0 + 24.0);
    for (heading, group) in [(tl!("Basic"), basic), (tl!("One colour"), modes)] {
        crate::ribbon::widgets::menu_heading(ui, heading);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            for (name, mode) in group {
                let next = PictureAdjust {
                    recolor: mode.clone(),
                    ..t.adjust.clone()
                };
                let selected = t.adjust.recolor == mode;
                if preview_tile(ui, &next, &name, selected).clicked() {
                    set_adjust(editor, &t, |a| a.recolor = mode.clone());
                    ui.close();
                }
            }
        });
    }
    options_entry(editor, ui, crate::panels::Section::ObjectPicture);
}

/// Picture Shape ▾: the shape gallery, as a mask. The first entry goes back to a rectangle.
pub(crate) fn shape_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some(t) = target(editor) else {
        return;
    };
    if ui
        .selectable_label(t.shape.is_none(), tl!("Rectangle (no shape)"))
        .clicked()
    {
        set_style(editor, &t, json!({ "shape": null }));
        ui.close();
        return;
    }
    let mut picked = None;
    let output = crate::shape_gallery::show_shape_gallery_masks(
        ui,
        &mut editor.ui.shape_gallery_query,
        t.shape,
        &mut |pick| picked = Some(pick),
    );
    editor.ui.shape_gallery_rects = output.icons;
    editor.ui.shape_gallery_search_rect = output.search_rect;
    if let Some(crate::shape_gallery::GalleryPick::Shape(kind)) = picked {
        set_style(editor, &t, json!({ "shape": kind }));
        ui.close();
    }
}

/// A small coloured square the author clicks to pick a colour.
pub(crate) fn color_swatch(ui: &mut Ui, hex: &str, name: &str, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    let p = palette(ui.ctx());
    let fill = coursecraft_render::parse_color(&coursecraft_course::Color(hex.to_owned()))
        .unwrap_or(Color32::GRAY);
    ui.painter()
        .rect_filled(rect.shrink(2.0), CornerRadius::same(3), fill);
    ui.painter().rect_stroke(
        rect.shrink(2.0),
        CornerRadius::same(3),
        Stroke::new(
            if selected { 2.0 } else { 1.0 },
            if selected { p.accent } else { p.border_strong },
        ),
        StrokeKind::Outside,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.to_owned()));
    crate::widgets::with_pointer(response, true).on_hover_text(name)
}

fn set_border(editor: &mut Editor, t: &Target, accent: &str, change: impl Fn(&mut Json)) {
    set_property(editor, t, |kind| {
        let mut outline = match kind {
            ObjectKind::Image {
                outline: Some(o), ..
            } => json!(o),
            _ => json!({ "color": accent, "width": 2.0 }),
        };
        change(&mut outline);
        json!({ "outline": outline })
    });
}

/// Picture Border ▾: colours, weight, dashes and No Border.
pub(crate) fn border_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some(t) = target(editor) else {
        return;
    };
    let accent = editor.session.course.theme.accent.0.clone();
    if ui
        .add_enabled(t.any_outline, egui::Button::new(tl!("No Border")))
        .on_disabled_hover_text(tl!("The picture has no border"))
        .clicked()
    {
        set_style(editor, &t, json!({ "outline": null }));
        ui.close();
    }
    ui.separator();
    ui.label(egui::RichText::new(tl!("Colour")).weak().small());
    let current = t.outline.as_ref().map(|o| o.color.0.to_uppercase());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        ui.set_max_width(7.0 * 24.0 + 24.0);
        let mut colours: Vec<(String, String)> =
            vec![(tl!("Course accent").to_owned(), accent.clone())];
        colours.extend(
            BORDER_COLORS
                .iter()
                .map(|(name, hex)| (crate::tc!("colour", *name).to_owned(), (*hex).to_owned())),
        );
        for (name, hex) in colours {
            let selected = current.as_deref() == Some(hex.to_uppercase().as_str());
            if color_swatch(ui, &hex, &name, selected).clicked() {
                set_border(editor, &t, &accent, |outline| {
                    outline["color"] = json!(hex);
                    if outline["width"].as_f64().is_none_or(|w| w <= 0.0) {
                        outline["width"] = json!(2.0);
                    }
                });
                ui.close();
            }
        }
    });
    ui.menu_button(tl!("Weight"), |ui| {
        let width = t.outline.as_ref().map(|o| o.width);
        for weight in BORDER_WEIGHTS {
            let on = width.is_some_and(|w| (w - weight).abs() < 0.01);
            if crate::widgets::radio(ui, on, format!("{weight} px")).clicked() {
                set_border(editor, &t, &accent, |outline| {
                    outline["width"] = json!(weight)
                });
                ui.close();
            }
        }
    });
    ui.menu_button(tl!("Dashes"), |ui| {
        let dash = t.outline.as_ref().map(|o| o.dash);
        for (style, name, value) in [
            (coursecraft_course::DashStyle::Solid, tl!("Solid"), "solid"),
            (coursecraft_course::DashStyle::Dash, tl!("Dashed"), "dash"),
            (coursecraft_course::DashStyle::Dot, tl!("Dotted"), "dot"),
            (
                coursecraft_course::DashStyle::DashDot,
                tl!("Dash and dot"),
                "dash_dot",
            ),
        ] {
            if crate::widgets::radio(ui, dash == Some(style), name).clicked() {
                set_border(editor, &t, &accent, |outline| {
                    outline["dash"] = json!(value);
                    outline["dash_pattern"] = Json::Null;
                });
                ui.close();
            }
        }
    });
    options_entry(editor, ui, crate::panels::Section::ObjectStyle);
}

/// Shadow presets: name, colour, offset x, offset y, blur.
pub(crate) const SHADOWS: [(&str, &str, f32, f32, f32); 4] = [
    ("Soft", "#00000066", 0.0, 4.0, 12.0),
    ("Lifted", "#00000055", 0.0, 12.0, 24.0),
    ("Hard", "#00000080", 6.0, 6.0, 0.0),
    ("Around", "#00000066", 0.0, 0.0, 16.0),
];

/// Glow sizes: name and radius in slide pixels.
pub(crate) const GLOWS: [(&str, f32); 3] = [
    ("Small glow", 6.0),
    ("Medium glow", 12.0),
    ("Large glow", 24.0),
];

/// Reflection presets: name, size (fraction of the height), opacity, gap, blur.
pub(crate) const REFLECTIONS: [(&str, f32, f32, f32, f32); 5] = [
    ("Faint reflection", 0.3, 0.35, 0.0, 0.0),
    ("Short reflection", 0.4, 0.55, 0.0, 0.0),
    ("Half reflection", 0.5, 0.5, 0.0, 2.0),
    ("Half reflection, apart", 0.5, 0.5, 10.0, 2.0),
    ("Tall reflection", 1.0, 0.4, 0.0, 4.0),
];

/// Soft edge presets: name and feather width in slide pixels.
pub(crate) const SOFT_EDGES: [(&str, f32); 5] = [
    ("Soft edge 4 px", 4.0),
    ("Soft edge 10 px", 10.0),
    ("Soft edge 20 px", 20.0),
    ("Soft edge 40 px", 40.0),
    ("Soft edge 80 px", 80.0),
];

/// Picture Effects ▾: shadow, glow, reflection and soft edge presets.
pub(crate) fn effects_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some(t) = target(editor) else {
        return;
    };
    let accent = editor.session.course.theme.accent.0.clone();
    ui.menu_button(tl!("Shadow"), |ui| {
        if crate::widgets::radio(ui, t.shadow.is_none(), tl!("No Shadow"))
            .clicked()
        {
            set_style(editor, &t, json!({ "shadow": null }));
            ui.close();
        }
        for (name, color, x, y, blur) in SHADOWS {
            let on = t.shadow.as_ref().is_some_and(|s| {
                s.color.0.eq_ignore_ascii_case(color)
                    && (s.offset_x - x).abs() < 0.01
                    && (s.offset_y - y).abs() < 0.01
                    && (s.blur - blur).abs() < 0.01
            });
            if crate::widgets::radio(ui, on, tl!(name)).clicked() {
                set_style(
                    editor,
                    &t,
                    json!({ "shadow": { "color": color, "offset_x": x, "offset_y": y, "blur": blur } }),
                );
                ui.close();
            }
        }
    });
    ui.menu_button(tl!("Glow"), |ui| {
        if crate::widgets::radio(ui, t.glow.is_none(), tl!("No Glow")).clicked() {
            set_style(editor, &t, json!({ "glow": null }));
            ui.close();
        }
        for (name, size) in GLOWS {
            let on = t
                .glow
                .as_ref()
                .is_some_and(|g| (g.size - size).abs() < 0.01);
            if crate::widgets::radio(ui, on, tl!(name)).clicked() {
                let color = t
                    .glow
                    .as_ref()
                    .map_or_else(|| accent.clone(), |g| g.color.0.clone());
                set_style(
                    editor,
                    &t,
                    json!({ "glow": { "color": color, "size": size } }),
                );
                ui.close();
            }
        }
    });
    ui.menu_button(tl!("Reflection"), |ui| {
        if crate::widgets::radio(ui, t.reflection.is_none(), tl!("No Reflection"))
            .clicked()
        {
            set_style(editor, &t, json!({ "reflection": null }));
            ui.close();
        }
        for (name, size, opacity, gap, blur) in REFLECTIONS {
            let on = t.reflection.as_ref().is_some_and(|r| {
                (r.size - size).abs() < 0.001
                    && (r.opacity - opacity).abs() < 0.001
                    && (r.gap - gap).abs() < 0.01
                    && (r.blur - blur).abs() < 0.01
            });
            if crate::widgets::radio(ui, on, tl!(name)).clicked() {
                set_style(
                    editor,
                    &t,
                    json!({ "reflection": { "size": size, "opacity": opacity, "gap": gap, "blur": blur } }),
                );
                ui.close();
            }
        }
    });
    ui.menu_button(tl!("Soft Edges"), |ui| {
        if crate::widgets::radio(ui, t.soft_edge.is_none(), tl!("No Soft Edges")).clicked() {
            set_style(editor, &t, json!({ "soft_edge": null }));
            ui.close();
        }
        for (name, width) in SOFT_EDGES {
            let on = t.soft_edge.is_some_and(|w| (w - width).abs() < 0.01);
            if crate::widgets::radio(ui, on, tl!(name)).clicked() {
                set_style(editor, &t, json!({ "soft_edge": width }));
                ui.close();
            }
        }
    });
    crate::effect_3d_ui::menus(ui, t.effect_3d.as_ref(), &mut |value| {
        set_style(editor, &t, json!({ "effect_3d": value }));
    });
    options_entry(editor, ui, crate::panels::Section::ObjectStyle);
}

/// The Format inspector's reflection and soft edge rows. Each committed edit is one `command`
/// (`image.set_style` for pictures, `object.set_effects` for shapes and buttons); turning the
/// reflection on starts from the "Half reflection" values.
pub(crate) fn effect_rows(
    ui: &mut Ui,
    slide: &str,
    object: &str,
    reflection: Option<&Reflection>,
    soft_edge: Option<f32>,
    command: &'static str,
    actions: &mut Vec<(&'static str, Json)>,
) {
    use crate::properties::inspector_row;
    let build_cmd = |patch: Json| -> (&'static str, Json) {
        let mut params = json!({ "slide": slide, "object": object });
        if let (Some(map), Some(extra)) = (params.as_object_mut(), patch.as_object()) {
            for (key, value) in extra {
                map.insert(key.clone(), value.clone());
            }
        }
        (command, params)
    };
    let push = |patch: Json, actions: &mut Vec<(&'static str, Json)>| {
        actions.push(build_cmd(patch));
    };
    inspector_row(ui, "Soft edge", |ui| {
        let id = egui::Id::unique((command, "soft_edge", object));
        if let Some(cmd) = crate::drag_preview::live_committed_number(
            ui,
            id,
            soft_edge.unwrap_or(0.0),
            0.0..=coursecraft_course::MAX_SOFT_EDGE,
            " px",
            slide,
            |width| {
                let value = if width > 0.0 {
                    json!(width)
                } else {
                    Json::Null
                };
                build_cmd(json!({ "soft_edge": value }))
            },
        ) {
            actions.push(cmd);
        }
    });
    inspector_row(ui, "Reflection", |ui| {
        let mut on = reflection.is_some();
        if crate::widgets::checkbox(ui, &mut on, tl!("Show reflection")).changed() {
            let next = if on {
                json!({ "size": 0.5, "opacity": 0.5, "gap": 0.0, "blur": 2.0 })
            } else {
                Json::Null
            };
            push(json!({ "reflection": next }), actions);
        }
    });
    let Some(current) = reflection else {
        return;
    };
    let (min_size, _) = coursecraft_course::REFLECTION_SIZE_RANGE;
    let rows: [(&str, &str, f32, f32, f32, &str, f32); 4] = [
        (
            "Reflection size",
            "size",
            current.size * 100.0,
            min_size * 100.0,
            100.0,
            " %",
            100.0,
        ),
        (
            "Reflection opacity",
            "opacity",
            current.opacity * 100.0,
            0.0,
            100.0,
            " %",
            100.0,
        ),
        (
            "Reflection gap",
            "gap",
            current.gap,
            0.0,
            coursecraft_course::MAX_REFLECTION_GAP,
            " px",
            1.0,
        ),
        (
            "Reflection blur",
            "blur",
            current.blur,
            0.0,
            coursecraft_course::MAX_REFLECTION_BLUR,
            " px",
            1.0,
        ),
    ];
    for (label, key, value, lo, hi, unit, divisor) in rows {
        inspector_row(ui, label, |ui| {
            let id = egui::Id::unique((command, "reflection", object, key));
            if let Some(cmd) = crate::drag_preview::live_committed_number(
                ui,
                id,
                value,
                lo..=hi,
                unit,
                slide,
                |entered| {
                    let mut next = current.clone();
                    let amount = entered / divisor;
                    match key {
                        "size" => next.size = amount,
                        "opacity" => next.opacity = amount,
                        "gap" => next.gap = amount,
                        _ => next.blur = amount,
                    }
                    let next = next.sanitised();
                    build_cmd(json!({ "reflection": {
                        "size": next.size, "opacity": next.opacity,
                        "gap": next.gap, "blur": next.blur
                    } }))
                },
            ) {
                actions.push(cmd);
            }
        });
    }
}

/// The Format inspector's picture adjustments: Brightness and Contrast in percent, a Recolour
/// choice and, for a duotone, its colour. Each committed edit is one `image.set_style`.
pub(crate) fn adjust_rows(
    ui: &mut Ui,
    slide: &str,
    object: &str,
    adjust: Option<&PictureAdjust>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    use crate::properties::inspector_row;
    let current = adjust.cloned().unwrap_or_default();
    let push = |next: &PictureAdjust, actions: &mut Vec<(&'static str, Json)>| {
        actions.push((
            "image.set_style",
            json!({ "slide": slide, "object": object, "adjust": adjust_json(next) }),
        ));
    };
    for (label, key, value) in [
        ("Brightness", "brightness", current.brightness),
        ("Contrast", "contrast", current.contrast),
    ] {
        inspector_row(ui, label, |ui| {
            let id = egui::Id::unique(("picture_adjust", object, key));
            if let Some(cmd) = crate::drag_preview::live_committed_number(
                ui,
                id,
                value * 100.0,
                -100.0..=100.0,
                " %",
                slide,
                |percent| {
                    let mut next = current.clone();
                    let amount = percent / 100.0;
                    if key == "brightness" {
                        next.brightness = amount;
                    } else {
                        next.contrast = amount;
                    }
                    (
                        "image.set_style",
                        json!({ "slide": slide, "object": object, "adjust": adjust_json(&next) }),
                    )
                },
            ) {
                actions.push(cmd);
            }
        });
    }
    let mode_name = |recolor: &Recolor| match recolor {
        Recolor::None => tl!("None"),
        Recolor::Greyscale => tl!("Greyscale"),
        Recolor::Sepia => tl!("Sepia"),
        Recolor::Washout => tl!("Faded"),
        Recolor::Duotone { .. } => tl!("Duotone"),
    };
    inspector_row(ui, "Recolour", |ui| {
        crate::widgets::styled_combo(ui, "prop_picture_recolor", ui.available_width().max(30.0))
            .selected_text(mode_name(&current.recolor))
            .show_ui(ui, |ui| {
                let duotone_color = match &current.recolor {
                    Recolor::Duotone { color } => color.clone(),
                    _ => coursecraft_course::Color(DUOTONES[0].1.to_owned()),
                };
                for mode in [
                    Recolor::None,
                    Recolor::Greyscale,
                    Recolor::Sepia,
                    Recolor::Washout,
                    Recolor::Duotone {
                        color: duotone_color,
                    },
                ] {
                    let selected =
                        std::mem::discriminant(&current.recolor) == std::mem::discriminant(&mode);
                    if ui.selectable_label(selected, mode_name(&mode)).clicked() && !selected {
                        let next = PictureAdjust {
                            recolor: mode,
                            ..current.clone()
                        };
                        push(&next, actions);
                    }
                }
            });
    });
    if let Recolor::Duotone { color } = &current.recolor {
        inspector_row(ui, "Duotone colour", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                for (name, hex) in DUOTONES {
                    let selected = color.0.eq_ignore_ascii_case(hex);
                    if color_swatch(ui, hex, tl!(name), selected).clicked() && !selected {
                        let next = PictureAdjust {
                            recolor: Recolor::Duotone {
                                color: coursecraft_course::Color(hex.to_owned()),
                            },
                            ..current.clone()
                        };
                        push(&next, actions);
                    }
                }
            });
        });
    }
    if adjust.is_some() {
        inspector_row(ui, "", |ui| {
            if ui.button(tl!("Reset adjustments")).clicked() {
                actions.push((
                    "image.set_style",
                    json!({ "slide": slide, "object": object, "adjust": null }),
                ));
            }
        });
    }
}
