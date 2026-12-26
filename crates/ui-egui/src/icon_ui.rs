//! Insert ▸ Icons: the icon library picker, and the icon section of the Format
//! inspector (course-model.md › Icons, docs/ui/ribbon.md › Insert,
//! docs/ui/contextual-tabs.md › Icon Tools).
//!
//! The picker only dispatches `icon.insert` and `icon.set`; the inspector
//! returns the command for the caller to run.

use coursecraft_course::{
    Color, ICON_MAX_PADDING, IconBackgroundShape, IconStyle, Object, ObjectKind, Outline,
};
use coursecraft_render::Icon;
use coursecraft_render::compose::ResolvedIcon;
use egui::{Id, Rect, RichText, Sense, Ui, Vec2};
use serde_json::{Value as Json, json};

use crate::dialog::{Action, Actions, Category, Dialog, Form};

/// Most tiles the picker draws at once; a search narrows the rest.
pub const MAX_TILES: usize = 300;
/// Side of one picker tile, in points.
const TILE: f32 = 40.0;

/// What a pick does.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PickerMode {
    /// Insert a new icon on the current slide.
    #[default]
    Insert,
    /// Swap the glyph of this icon (slide id, object id).
    Replace(String, String),
    /// Pick a bullet for the Bullets and Numbering window.
    Bullet,
    /// Put the icon in this button, or swap the one it has (slide id, object id).
    Button(String, String),
}

/// The Insert ▸ Icons window.
#[derive(Debug, Default)]
pub struct IconPickerState {
    pub open: bool,
    pub mode: PickerMode,
    pub query: String,
    /// `None` shows every category.
    pub category: Option<&'static str>,
    pub style: IconStyle,
    pub selected: Option<&'static str>,
    pub(crate) rect: Option<Rect>,
}

impl IconPickerState {
    /// Whether `pos` is over the window (as of the last frame it was drawn).
    #[must_use]
    pub fn contains(&self, pos: egui::Pos2) -> bool {
        self.open && self.rect.is_some_and(|r| r.contains(pos))
    }
}

pub(crate) fn library_style(style: IconStyle) -> coursecraft_icons::Style {
    match style {
        IconStyle::Filled => coursecraft_icons::Style::Filled,
        IconStyle::Outlined => coursecraft_icons::Style::Outlined,
        IconStyle::Round => coursecraft_icons::Style::Round,
        IconStyle::Sharp => coursecraft_icons::Style::Sharp,
    }
}

/// English label of a style.
#[must_use]
pub fn style_label(style: IconStyle) -> &'static str {
    match style {
        IconStyle::Filled => "Filled",
        IconStyle::Outlined => "Outlined",
        IconStyle::Round => "Round",
        IconStyle::Sharp => "Sharp",
    }
}

/// English label of a background shape.
#[must_use]
pub fn background_label(shape: Option<IconBackgroundShape>) -> &'static str {
    match shape {
        None => "None",
        Some(IconBackgroundShape::Circle) => "Circle",
        Some(IconBackgroundShape::Square) => "Square",
        Some(IconBackgroundShape::Rounded) => "Rounded Square",
    }
}

/// English label of a library category (`social` → `Social`).
fn category_label(category: &str) -> String {
    if category == "av" {
        return "Audio and Video".to_owned();
    }
    let mut chars = category.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The picture beside an icon category's name.
fn category_icon(category: Option<&str>) -> Icon {
    match category {
        None => Icon::SquaresFour,
        Some("av") => Icon::PlayCircle,
        Some("navigation" | "arrows" | "maps") => Icon::ArrowRight,
        Some("communication" | "social") => Icon::Article,
        Some("education" | "learning") => Icon::GraduationCap,
        Some("file" | "files" | "content" | "editor") => Icon::Notepad,
        Some("alert" | "notification" | "status") => Icon::Warning,
        Some("device" | "devices" | "hardware") => Icon::Monitor,
        Some("image" | "photo") => Icon::Image,
        Some("home" | "places") => Icon::House,
        Some("action" | "actions") => Icon::CursorClick,
        Some("toggle" | "controls") => Icon::SlidersHorizontal,
        Some(_) => Icon::Shapes,
    }
}

/// Whether an icon can be inserted now, with the reason when it cannot.
pub(crate) fn available(editor: &crate::Editor) -> Result<(), &'static str> {
    if editor.is_editing_custom_state() {
        return Err(crate::STATE_LOCK_TOOLTIP);
    }
    if editor.selection.slide.is_empty() {
        return Err("Select a slide first");
    }
    Ok(())
}

/// Open the picker to insert a new icon.
pub fn open_picker(editor: &mut crate::Editor) {
    let state = &mut editor.ui.insert_text.icon;
    state.open = true;
    state.mode = PickerMode::Insert;
}

/// Open the picker to choose an icon bullet for the Bullets and Numbering window.
pub fn open_bullet_picker(editor: &mut crate::Editor) {
    let state = &mut editor.ui.insert_text.icon;
    state.open = true;
    state.mode = PickerMode::Bullet;
}

/// Close the picker when it was opened for a bullet.
pub(crate) fn close_bullet_picker(editor: &mut crate::Editor) {
    let state = &mut editor.ui.insert_text.icon;
    if state.mode == PickerMode::Bullet {
        state.open = false;
        state.rect = None;
        state.mode = PickerMode::Insert;
    }
}

/// Open the picker to swap the glyph of the one selected icon.
pub fn open_replace(editor: &mut crate::Editor, slide: &str, object: &Object) {
    let ObjectKind::Icon { name, style, .. } = &object.kind else {
        return;
    };
    let state = &mut editor.ui.insert_text.icon;
    state.open = true;
    state.mode = PickerMode::Replace(slide.to_owned(), object.id.clone());
    state.style = *style;
    state.selected = coursecraft_icons::get(name).map(|icon| icon.name);
}

/// Open the picker to give the selected button an icon, or swap the one it has.
pub fn open_button_picker(editor: &mut crate::Editor, slide: &str, object: &Object) {
    let ObjectKind::Button { icon, .. } = &object.kind else {
        return;
    };
    let state = &mut editor.ui.insert_text.icon;
    state.open = true;
    state.mode = PickerMode::Button(slide.to_owned(), object.id.clone());
    if let Some(icon) = icon {
        state.style = icon.style;
        state.selected = coursecraft_icons::get(&icon.name).map(|i| i.name);
    }
}

/// Put the icon `name` on the current slide in `style`, selected. One undo step.
pub fn insert_icon(editor: &mut crate::Editor, name: &str, style: IconStyle) -> bool {
    if let Err(reason) = available(editor) {
        editor.set_status(tl!(reason));
        return false;
    }
    let fill = editor.session.course.theme.text.0.clone();
    let mut params = json!({
        "slide": editor.selection.slide,
        "name": name,
        "style": style,
        "fill": fill,
    });
    if let Some(layer) = &editor.selection.layer {
        params["layer"] = json!(layer);
    }
    let Some(result) = editor.run("icon.insert", params) else {
        return false;
    };
    if let Some(id) = result.get("id").and_then(Json::as_str) {
        editor.selection.set_many([id.to_owned()]);
    }
    true
}

fn replace_icon(
    editor: &mut crate::Editor,
    slide: &str,
    object: &str,
    name: &str,
    style: IconStyle,
) {
    let mut params = json!({ "slide": slide, "object": object, "name": name });
    // Keep the icon's style when the new glyph has it; else the engine falls back.
    if coursecraft_icons::get(name).is_some_and(|i| i.glyph(library_style(style)).is_some()) {
        params["style"] = json!(style);
    }
    editor.run("icon.set", params);
}

/// Draw one icon preview filling `rect`.
fn paint_preview(ui: &Ui, rect: Rect, glyph: coursecraft_icons::Glyph, color: egui::Color32) {
    let icon = ResolvedIcon {
        path: glyph.path.to_owned(),
        even_odd: glyph.even_odd,
        fill: color,
        outline: None,
        background: None,
    };
    coursecraft_render::vector_icon::paint_icon(ui.painter(), rect, 1.0, &icon, |c| c);
}

/// Draw the Insert ▸ Icons window.
pub fn show_icon_window(editor: &mut crate::Editor, ctx: &egui::Context) {
    if !editor.ui.insert_text.icon.open {
        editor.ui.insert_text.icon.rect = None;
        return;
    }
    let mut open = true;
    let mut close = false;
    let mut pick: Option<&'static str> = None;
    let bullet_mode = editor.ui.insert_text.icon.mode == PickerMode::Bullet;
    let replacing = matches!(
        editor.ui.insert_text.icon.mode,
        PickerMode::Replace(..) | PickerMode::Button(..)
    );
    let avail_err = if replacing || bullet_mode {
        None
    } else {
        available(editor).err()
    };
    let can_insert = avail_err.is_none();
    let title = if bullet_mode {
        tl!("Icon Bullet")
    } else if replacing {
        tl!("Change Icon")
    } else {
        tl!("Icons")
    };
    let response = Dialog::new(title, Id::unique("insert_icon_window"))
        .pinned_top()
        .open(&mut open)
        .width(crate::dialog::DIALOG_LARGE)
        .height(crate::dialog::DIALOG_LARGE_HEIGHT)
        .show_with_footer(ctx, |dialog| {
            let state = &mut editor.ui.insert_text.icon;
            let names: Vec<(Option<&'static str>, String)> =
                std::iter::once((None, tl!("All icons").to_owned()))
                    .chain(
                        coursecraft_icons::categories()
                            .iter()
                            .map(|c| (Some(*c), tl!(&category_label(c)).to_owned())),
                    )
                    .collect();
            let categories: Vec<Category<'_, Option<&'static str>>> = names
                .iter()
                .map(|(key, label)| Category::new(*key, category_icon(*key), label))
                .collect();
            let mut chosen = state.category;
            dialog.categories(&mut chosen, &categories, |dialog, category| {
                dialog.body(|ui| {
                    state.category = category;
                    crate::widgets::text_field(
                        ui,
                        egui::TextEdit::singleline(&mut state.query)
                            .align(crate::i18n::text_edit_align())
                            .id_salt("insert_icon_search")
                            .hint_text(tl!("Search icons by name"))
                            .desired_width(ui.available_width()),
                    );
                    let form = Form::new(ui, &[tl!("Style")]);
                    form.row(ui, tl!("Style"), |ui, _| {
                        for style in IconStyle::ALL {
                            ui.selectable_value(&mut state.style, style, tl!(style_label(style)));
                        }
                    });
                    let hits = coursecraft_icons::search(&state.query, state.category);
                    if hits.is_empty() {
                        ui.label(tl!("No icon matches the search."));
                    }
                    let color = ui.visuals().text_color();
                    let accent = coursecraft_render::palette(ui.ctx()).accent;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                        for icon in hits.iter().take(MAX_TILES) {
                            let Some((_, glyph)) =
                                icon.glyph_or_fallback(library_style(state.style))
                            else {
                                continue;
                            };
                            let (rect, response) =
                                ui.allocate_exact_size(Vec2::splat(TILE), Sense::click());
                            let is_selected = state.selected == Some(icon.name);
                            if ui.is_rect_visible(rect) {
                                if is_selected || response.hovered() {
                                    let fill = if is_selected {
                                        accent.gamma_multiply(0.35)
                                    } else {
                                        ui.visuals().widgets.hovered.weak_bg_fill
                                    };
                                    ui.painter().rect_filled(rect, 4.0, fill);
                                }
                                paint_preview(ui, rect.shrink(8.0), glyph, color);
                            }
                            crate::widgets::paint_focus_ring(ui, rect, 4, &response);
                            let icon_label = icon.label();
                            let label = if icon_label.chars().count() < 3 {
                                craft_i18n::fmt(
                                    crate::tl!("Icon {name}"),
                                    &[("name", icon_label.as_str())],
                                )
                            } else {
                                icon_label.clone()
                            };
                            response.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::Role::Button,
                                    true,
                                    is_selected,
                                    label.clone(),
                                )
                            });
                            let response = crate::widgets::with_pointer(response, true)
                                .on_hover_text(icon_label);
                            if response.clicked() {
                                state.selected = Some(icon.name);
                            }
                            if response.double_clicked() {
                                state.selected = Some(icon.name);
                                pick = Some(icon.name);
                            }
                        }
                    });
                    if hits.len() > MAX_TILES {
                        ui.label(
                            RichText::new(crate::i18n::translate_with(
                                "{shown} of {total}",
                                &[
                                    ("shown", &MAX_TILES.to_string()),
                                    ("total", &hits.len().to_string()),
                                ],
                            ))
                            .small()
                            .weak(),
                        )
                        .on_hover_text(tl!("Search to narrow the icons shown."));
                    }
                })
            });
            let state = &editor.ui.insert_text.icon;
            let label = if bullet_mode {
                tl!("Use as bullet")
            } else if replacing {
                tl!("Change icon")
            } else {
                tl!("Insert")
            };
            let disabled_reason = avail_err
                .map(|r| tl!(r))
                .unwrap_or_else(|| tl!("Select an icon first"));
            let actions = Actions::new().cancel(tl!("Close")).primary_enabled(
                label,
                state.selected.is_some() && can_insert,
                disabled_reason,
            );
            let ((), action) = dialog.actions_with(actions, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if let Some(name) = state.selected {
                        ui.label(RichText::new(name.replace('_', " ")).strong());
                    }
                    ui.label(RichText::new(coursecraft_icons::ATTRIBUTION).small().weak());
                });
            });
            match action {
                Some(Action::Primary) => pick = pick.or(state.selected),
                Some(_) => close = true,
                None => {}
            }
        });
    editor.ui.insert_text.icon.rect = response.map(|r| r.response.rect);
    if let Some(name) = pick
        && can_insert
    {
        let style = editor.ui.insert_text.icon.style;
        match editor.ui.insert_text.icon.mode.clone() {
            PickerMode::Insert => {
                if insert_icon(editor, name, style) {
                    close = true;
                }
            }
            PickerMode::Replace(slide, object) => {
                replace_icon(editor, &slide, &object, name, style);
                close = true;
            }
            PickerMode::Bullet => {
                if let Some(choice) = crate::bullets_dialog::icon_choice(name, style) {
                    editor.ui.insert_text.bullets.use_bullet(choice);
                }
                close = true;
            }
            PickerMode::Button(slide, object) => {
                let mut params = json!({ "slide": slide, "object": object, "name": name });
                if coursecraft_icons::get(name)
                    .is_some_and(|i| i.glyph(library_style(style)).is_some())
                {
                    params["style"] = json!(style);
                }
                editor.run("button.set_icon", params);
                close = true;
            }
        }
    }
    if close || !open {
        let state = &mut editor.ui.insert_text.icon;
        state.open = false;
        state.rect = None;
    }
}

/// A colour field whose text survives between frames while the author types.
fn color_row(
    ui: &mut Ui,
    label: &str,
    current: &str,
    salt: &'static str,
    object: &str,
) -> Option<String> {
    let id = Id::unique((salt, object));
    let (mut source, mut draft) = ui
        .data_mut(|d| d.get_temp::<(String, String)>(id))
        .unwrap_or_default();
    if source != current {
        source = current.to_owned();
        draft = current.to_owned();
    }
    let mut out = None;
    crate::properties::inspector_row(ui, label, |ui| {
        let (response, valid) = crate::properties::show_color_field(ui, "", &mut draft, salt);
        if crate::properties::is_committed(&response, ui) && valid && draft.trim() != current {
            out = Some(draft.trim().to_owned());
        }
    });
    ui.data_mut(|d| d.insert_temp(id, (source, draft)));
    out
}

/// English label of a button icon position.
#[must_use]
pub fn button_position_label(position: coursecraft_course::ButtonIconPosition) -> &'static str {
    use coursecraft_course::ButtonIconPosition as Pos;
    match position {
        Pos::Left => "Left of label",
        Pos::Right => "Right of label",
        Pos::Top => "Above label",
        Pos::Only => "Icon only",
    }
}

/// The icon rows of a button in the Format inspector: the icon's name, where it sits,
/// its colour (empty follows the label) and remove. Returns the `button.set_icon` to run.
pub fn button_icon_section(
    ui: &mut Ui,
    slide: &str,
    object: &Object,
) -> Option<(&'static str, Json)> {
    let ObjectKind::Button { icon, .. } = &object.kind else {
        return None;
    };
    crate::properties::inspector_section_header(ui, "Icon");
    let Some(icon) = icon else {
        ui.label(RichText::new(tl!("No icon. Use Button Tools > Icons to add one.")).weak());
        return None;
    };
    let set = |patch: Json| -> (&'static str, Json) {
        let mut params = json!({ "slide": slide, "object": object.id });
        if let (Some(params), Some(patch)) = (params.as_object_mut(), patch.as_object()) {
            for (key, value) in patch {
                params.insert(key.clone(), value.clone());
            }
        }
        ("button.set_icon", params)
    };
    let mut action = None;
    crate::properties::inspector_row(ui, "Icon", |ui| {
        ui.label(icon.name.replace('_', " "));
    });
    crate::properties::inspector_row(ui, "Position", |ui| {
        egui::ComboBox::from_id_salt(("button_icon_position", &object.id))
            .selected_text(tl!(button_position_label(icon.position)))
            .show_ui(ui, |ui| {
                for option in coursecraft_course::ButtonIconPosition::ALL {
                    if ui
                        .add(egui::Button::selectable(
                            icon.position == option,
                            tl!(button_position_label(option)),
                        ))
                        .clicked()
                        && icon.position != option
                    {
                        action = Some(set(json!({ "position": option })));
                    }
                }
            });
    });
    let current = icon.color.as_ref().map_or("", |c| c.0.as_str());
    if let Some(color) = color_row(
        ui,
        tl!("Icon colour"),
        current,
        "button_icon_color",
        &object.id,
    ) {
        action = Some(set(json!({ "color": color })));
    }
    ui.horizontal(|ui| {
        if icon.color.is_some() && ui.button(tl!("Follow label colour")).clicked() {
            action = Some(set(json!({ "color": null })));
        }
        if ui.button(tl!("Remove icon")).clicked() {
            action = Some(set(json!({ "icon": null })));
        }
    });
    action
}

fn outline_json(outline: &Outline) -> Json {
    json!(outline)
}

/// The icon section of the Format inspector. Returns the command to run.
pub fn inspector_section(
    ui: &mut Ui,
    slide: &str,
    object: &Object,
) -> Option<(&'static str, Json)> {
    let ObjectKind::Icon {
        name,
        style,
        fill,
        outline,
        background,
        ..
    } = &object.kind
    else {
        return None;
    };
    let set = |patch: Json| -> (&'static str, Json) {
        let mut params = json!({ "slide": slide, "object": object.id });
        if let (Some(params), Some(patch)) = (params.as_object_mut(), patch.as_object()) {
            for (key, value) in patch {
                params.insert(key.clone(), value.clone());
            }
        }
        ("icon.set", params)
    };
    let mut action = None;
    let library = coursecraft_icons::get(name);

    crate::properties::inspector_row(ui, "Icon", |ui| {
        ui.label(name.replace('_', " "));
    });
    crate::properties::inspector_row(ui, "Style", |ui| {
        egui::ComboBox::from_id_salt(("icon_style", &object.id))
            .selected_text(tl!(style_label(*style)))
            .show_ui(ui, |ui| {
                for option in IconStyle::ALL {
                    let has = library.is_some_and(|i| i.glyph(library_style(option)).is_some());
                    let response = ui
                        .add_enabled(
                            has,
                            egui::Button::selectable(*style == option, tl!(style_label(option))),
                        )
                        .on_disabled_hover_text(tl!("This icon has no such style"));
                    if response.clicked() && *style != option {
                        action = Some(set(json!({ "style": option })));
                    }
                }
            });
    });
    if let Some(value) = color_row(ui, "Fill", &fill.0, "icon_fill", &object.id) {
        action = Some(set(json!({ "fill": value })));
    }

    // Glyph outline.
    let mut has_outline = outline.is_some();
    crate::properties::inspector_row(ui, "Outline", |ui| {
        if crate::widgets::checkbox(ui, &mut has_outline, "").changed() {
            action = Some(set(if has_outline {
                json!({ "outline": { "color": "#000000", "width": 1.0 } })
            } else {
                json!({ "outline": null })
            }));
        }
    });
    if let Some(current) = outline {
        if let Some(value) = color_row(
            ui,
            "Outline Colour",
            &current.color.0,
            "icon_outline_color",
            &object.id,
        ) {
            let mut next = current.clone();
            next.color = Color(value);
            action = Some(set(json!({ "outline": outline_json(&next) })));
        }
        crate::properties::inspector_row(ui, "Outline Width", |ui| {
            let id = ui.make_persistent_id(("icon_outline_width", object.id.as_str()));
            if let (_, Some((_, cmd))) = crate::drag_preview::live_committed_drag(
                ui,
                id,
                current.width,
                |d| d.speed(0.1).range(0.0..=50.0).suffix(" px"),
                slide,
                |width| {
                    let mut next = current.clone();
                    next.width = width;
                    set(json!({ "outline": outline_json(&next) }))
                },
            ) {
                action = Some(cmd);
            }
        });
    }

    // Background shape.
    let current_shape = background.as_ref().map(|b| b.shape);
    crate::properties::inspector_row(ui, "Background", |ui| {
        egui::ComboBox::from_id_salt(("icon_background", &object.id))
            .selected_text(tl!(background_label(current_shape)))
            .show_ui(ui, |ui| {
                let options =
                    std::iter::once(None).chain(IconBackgroundShape::ALL.into_iter().map(Some));
                for option in options {
                    if ui
                        .selectable_label(current_shape == option, tl!(background_label(option)))
                        .clicked()
                        && current_shape != option
                    {
                        action = Some(set(
                            json!({ "background": background_patch(background.as_ref(), option) }),
                        ));
                    }
                }
            });
    });
    if let Some(current) = background {
        if let Some(value) = color_row(
            ui,
            "Background Colour",
            &current.fill.0,
            "icon_background_fill",
            &object.id,
        ) {
            let mut next = current.clone();
            next.fill = Color(value);
            action = Some(set(json!({ "background": next })));
        }
        crate::properties::inspector_row(ui, "Padding", |ui| {
            let id = ui.make_persistent_id(("icon_bg_padding", object.id.as_str()));
            if let (_, Some((_, cmd))) = crate::drag_preview::live_committed_drag(
                ui,
                id,
                current.padding * 100.0,
                |d| {
                    d.speed(0.5)
                        .range(0.0..=ICON_MAX_PADDING * 100.0)
                        .suffix(" %")
                },
                slide,
                |padding| {
                    let mut next = current.clone();
                    next.padding = (padding / 100.0).clamp(0.0, ICON_MAX_PADDING);
                    set(json!({ "background": next }))
                },
            ) {
                action = Some(cmd);
            }
        });
        let mut has_border = current.outline.is_some();
        crate::properties::inspector_row(ui, "Background Border", |ui| {
            if crate::widgets::checkbox(ui, &mut has_border, "").changed() {
                let mut next = current.clone();
                next.outline = has_border.then(|| Outline {
                    color: Color("#000000".into()),
                    width: 1.0,
                    dash: coursecraft_course::DashStyle::Solid,
                    dash_pattern: None,
                    join: coursecraft_course::LineJoin::Miter,
                    miter_limit: None,
                });
                action = Some(set(json!({ "background": next })));
            }
        });
    }
    action
}

/// The background after choosing `shape`: keeps the colours, white by default.
#[must_use]
pub fn background_patch(
    current: Option<&coursecraft_course::IconBackground>,
    shape: Option<IconBackgroundShape>,
) -> Json {
    match shape {
        None => Json::Null,
        Some(shape) => {
            let mut next = current
                .cloned()
                .unwrap_or(coursecraft_course::IconBackground {
                    shape,
                    fill: Color("#FFFFFF".into()),
                    outline: None,
                    padding: coursecraft_course::icon_padding(),
                });
            next.shape = shape;
            json!(next)
        }
    }
}
