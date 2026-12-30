//! The ribbon's own ▾ menus: the colour palettes of Shape Fill, Shape Outline and Button Fill,
//! Quick Styles, Background Styles, Question Banks, Play Video and the table grid.
//!
//! Each pick is one undo step on everything selected, through the engine commands Properties
//! uses. While a state is being edited the pick goes to that state, as in Properties.

use coursecraft_course::{
    Color, DashStyle, Object, ObjectKind, Outline, TextStyle, ThemeColorSlot,
};
use egui::{Align2, Color32, CornerRadius, FontId, Sense, Stroke, StrokeKind, Ui, vec2};
use serde_json::{Value as Json, json};

use super::spec::RibbonMenu;
use crate::Editor;
use crate::dock::Panel;
use crate::panels::Section;
use crate::picture_style::BORDER_WEIGHTS;

/// No fill, as the engine stores it for shapes and buttons.
const CLEAR: &str = "#00000000";
const OPEN_SLIDE: &str = "Open a slide first";
const PICK_FILL: &str = "Select a shape, text box or button first";
const PICK_OUTLINE: &str = "Select a shape, line, text box or button first";

/// Whether a menu can be opened now, or why not.
pub fn available(editor: &Editor, menu: RibbonMenu) -> Result<(), &'static str> {
    match menu {
        RibbonMenu::Fill | RibbonMenu::Outline | RibbonMenu::QuickStyles => {
            targets(editor, menu).map(|_| ())
        }
        RibbonMenu::ButtonBorder => {
            if crate::button_border::has_target(editor) {
                Ok(())
            } else {
                Err("Select a button first")
            }
        }
        RibbonMenu::BackgroundStyles => {
            if editor.ui.feedback_layouts_view {
                Err("Feedback layouts take their background from the slide")
            } else if editor
                .session
                .course
                .slide(&editor.selection.slide)
                .is_some()
            {
                Ok(())
            } else {
                Err("Select a slide first")
            }
        }
        RibbonMenu::QuestionBanks => {
            if editor.ui.master_view {
                Err("Not available in slide masters")
            } else {
                Ok(())
            }
        }
        RibbonMenu::PlayVideo => match video(editor) {
            Some((_, _, _, true)) => Err("Unlock the object first"),
            Some(_) => Ok(()),
            None => Err("Select one video first"),
        },
        RibbonMenu::TableGrid => super::ui_available(editor, super::UiAction::Table),
        RibbonMenu::More => Ok(()),
    }
}

/// Run from command search, where there is no button to open the menu under: show the same
/// settings in their panel.
pub fn run(editor: &mut Editor, menu: RibbonMenu) {
    let (panel, section) = match menu {
        RibbonMenu::Fill
        | RibbonMenu::Outline
        | RibbonMenu::ButtonBorder
        | RibbonMenu::QuickStyles => (Panel::Properties, Some(Section::ObjectStyle)),
        RibbonMenu::BackgroundStyles => (Panel::Properties, Some(Section::SlideBackground)),
        RibbonMenu::PlayVideo => (Panel::Properties, Some(Section::ObjectVideo)),
        RibbonMenu::QuestionBanks => (Panel::Slides, None),
        RibbonMenu::TableGrid | RibbonMenu::More => return,
    };
    crate::panels::open_at(editor, panel, section);
}

/// Draw a menu.
pub fn show(editor: &mut Editor, ui: &mut Ui, menu: RibbonMenu) {
    match menu {
        RibbonMenu::Fill => fill_menu(editor, ui),
        RibbonMenu::Outline => outline_menu(editor, ui),
        RibbonMenu::ButtonBorder => crate::button_border::border_menu(editor, ui),
        RibbonMenu::QuickStyles => quick_styles_menu(editor, ui),
        RibbonMenu::BackgroundStyles => background_menu(editor, ui),
        RibbonMenu::QuestionBanks => banks_menu(editor, ui),
        RibbonMenu::PlayVideo => play_video_menu(editor, ui),
        RibbonMenu::TableGrid => super::table_grid::show(editor, ui),
        RibbonMenu::More => {}
    }
}

/// "More options…" at the bottom of a menu: the same settings in Properties.
pub(crate) fn more_options(editor: &mut Editor, ui: &mut Ui, section: Section) {
    ui.separator();
    if ui.button(tl!("More options…")).clicked() {
        crate::panels::open_at(editor, Panel::Properties, Some(section));
        ui.close();
    }
}

// ---------------------------------------------------------------------------
// The colour palette
// ---------------------------------------------------------------------------

/// The eyedropper's name for a palette.
fn field_key(name: &str) -> String {
    crate::eyedropper::field_key(&("ribbon_palette", name))
}

/// The Properties colour picker inside a ribbon menu, starting at `current`. Returns a colour
/// when one is chosen: a swatch closes the menu, a drag across the wheel counts once, on
/// release, and leaves the menu open.
pub(crate) fn palette(ui: &mut Ui, name: &'static str, current: &str) -> Option<String> {
    let id = egui::Id::unique(("ribbon_palette", name));
    let (mut hex, mut pending) = ui
        .data(|d| d.get_temp::<(String, bool)>(id))
        .filter(|(_, pending)| *pending)
        .unwrap_or_else(|| (current.to_owned(), false));
    let parsed = coursecraft_render::parse_color(&Color(hex.trim().to_owned()));
    let swatch = crate::properties::color_picker_body(
        ui,
        &mut hex,
        parsed,
        id,
        &field_key(name),
        &mut pending,
    );
    let chosen = swatch || (pending && !ui.input(|i| i.pointer.any_down()));
    ui.data_mut(|d| d.insert_temp(id, (hex.clone(), pending && !chosen)));
    if !chosen {
        return None;
    }
    crate::properties::remember_color(ui.ctx(), &hex);
    if swatch {
        ui.close();
    }
    Some(hex)
}

/// A colour picked with the eyedropper from the palette `name`: the menu closed when the pick
/// started, so the ribbon asks for it every frame.
fn picked_from_window(ctx: &egui::Context, name: &str) -> Option<String> {
    let color = crate::eyedropper::take_pending(ctx, &field_key(name))?;
    let hex = crate::properties::color_to_hex(color);
    crate::properties::remember_color(ctx, &hex);
    Some(hex)
}

/// Apply the colour the eyedropper took for this menu, if any.
pub fn take_eyedropper(editor: &mut Editor, ctx: &egui::Context, menu: RibbonMenu) {
    match menu {
        RibbonMenu::Fill => {
            if let Some(hex) = picked_from_window(ctx, "fill") {
                set_fill(editor, Some(&hex));
            }
        }
        RibbonMenu::Outline => {
            if let Some(hex) = picked_from_window(ctx, "outline") {
                set_outline_color(editor, &hex);
            }
        }
        RibbonMenu::ButtonBorder => {
            if let Some(hex) = picked_from_window(ctx, "button_border") {
                crate::button_border::set_color(editor, &hex);
            }
        }
        RibbonMenu::BackgroundStyles => {
            if let Some(hex) = picked_from_window(ctx, "background") {
                set_background(editor, Some(&hex));
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Fill, outline and Quick Styles
// ---------------------------------------------------------------------------

/// The objects a style menu changes.
struct Targets {
    slide: String,
    objects: Vec<Object>,
    /// The state being edited: picks go to it instead of the object.
    state: Option<String>,
}

fn takes(menu: RibbonMenu, kind: &ObjectKind) -> bool {
    match kind {
        ObjectKind::Shape { .. } | ObjectKind::Text { .. } | ObjectKind::Button { .. } => true,
        ObjectKind::Path { path } => menu != RibbonMenu::Fill || path.closed,
        _ => false,
    }
}

fn targets(editor: &Editor, menu: RibbonMenu) -> Result<Targets, &'static str> {
    if editor.ui.story_view {
        return Err(OPEN_SLIDE);
    }
    let reason = if menu == RibbonMenu::Fill {
        PICK_FILL
    } else {
        PICK_OUTLINE
    };
    let slide = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .ok_or(OPEN_SLIDE)?;
    let editing = editor
        .editing_custom_state()
        .filter(|s| s.slide_id == slide.id);
    if let Some(session) = editing {
        if session.selected_extra.is_some() {
            return Err("Use Properties › Object to style this part of the state");
        }
        let (object, _) = slide.object(&session.object_id).ok_or(reason)?;
        if !takes(menu, &object.kind) {
            return Err(reason);
        }
        if menu != RibbonMenu::Outline && matches!(object.kind, ObjectKind::Text { .. }) {
            return Err("A text box keeps its fill in every state");
        }
        return Ok(Targets {
            slide: slide.id.clone(),
            objects: vec![object.clone()],
            state: Some(session.state_name.clone()),
        });
    }
    let objects: Vec<Object> = editor
        .selection
        .ids()
        .iter()
        .filter_map(|id| slide.object(id).map(|(o, _)| o))
        .filter(|o| takes(menu, &o.kind))
        .cloned()
        .collect();
    if objects.is_empty() {
        return Err(reason);
    }
    if objects.iter().all(|o| o.locked) {
        return Err("Unlock the object first");
    }
    Ok(Targets {
        slide: slide.id.clone(),
        objects,
        state: None,
    })
}

/// The fill an object shows, `None` for no fill.
fn fill_of(kind: &ObjectKind) -> Option<String> {
    let color = match kind {
        ObjectKind::Shape { fill, .. } | ObjectKind::Button { fill, .. } => Some(fill),
        ObjectKind::Text { fill, .. } => fill.as_ref(),
        ObjectKind::Path { path } => path.fill.as_ref(),
        _ => None,
    }?;
    (color.0 != CLEAR).then(|| color.0.clone())
}

fn outline_of(kind: &ObjectKind) -> Option<&Outline> {
    match kind {
        ObjectKind::Shape { outline, .. }
        | ObjectKind::Button { outline, .. }
        | ObjectKind::Text { outline, .. } => outline.as_ref(),
        ObjectKind::Path { path } => Some(&path.outline),
        _ => None,
    }
}

/// The state of the first target being edited.
fn state_of(t: &Targets) -> Option<&coursecraft_course::StateDef> {
    let name = t.state.as_ref()?;
    t.objects.first()?.states.iter().find(|s| s.name == *name)
}

/// The fill the first target shows now.
fn shown_fill(t: &Targets) -> Option<String> {
    if let Some(fill) = state_of(t).and_then(|s| s.fill.as_ref()) {
        return (fill.0 != CLEAR).then(|| fill.0.clone());
    }
    fill_of(&t.objects.first()?.kind)
}

/// The outline `object` shows now, in the state being edited if there is one.
fn shown_outline(t: &Targets, object: &Object) -> Option<Outline> {
    if let Some(state) = state_of(t) {
        if state.clear_outline {
            return None;
        }
        if state.outline.is_some() {
            return state.outline.clone();
        }
    }
    outline_of(&object.kind).cloned()
}

/// What a pick changes on one object.
#[derive(Default)]
struct Look {
    /// `Some(None)` clears the fill.
    fill: Option<Option<String>>,
    /// `Some(null)` clears the outline.
    outline: Option<Json>,
    text: Option<String>,
}

/// Run one pick as one undo step: `look` gives each object its change.
fn apply(editor: &mut Editor, menu: RibbonMenu, look: impl Fn(&Targets, &Object) -> Look) {
    // Text being typed is committed first, so the pick acts on what is on the slide.
    if editor.ui.inline_edit.is_some() {
        crate::canvas::commit_inline_edit(editor);
    }
    let Ok(t) = targets(editor, menu) else {
        return;
    };
    let mut steps: Vec<(String, Json)> = Vec::new();
    for object in t.objects.iter().filter(|o| !o.locked) {
        let change = look(&t, object);
        if let Some(state) = &t.state {
            let mut patch = json!({});
            if let Some(fill) = change.fill {
                patch["fill"] = json!(fill.unwrap_or_else(|| CLEAR.to_owned()));
                patch["fill_style"] = Json::Null;
                patch["clear_fill_style"] = json!(false);
            }
            if let Some(outline) = change.outline {
                // A state hides an inherited outline with `clear_outline`.
                patch["clear_outline"] =
                    json!(outline.is_null() && outline_of(&object.kind).is_some());
                patch["outline"] = outline;
            }
            // The text of a button looks the same in every state.
            if let (
                Some(color),
                ObjectKind::Shape {
                    text: Some(text), ..
                },
            ) = (change.text, &object.kind)
            {
                let style = state_of(&t)
                    .and_then(|s| s.text_style.as_ref())
                    .unwrap_or(&text.style);
                patch["text_style"] = recolored(style, &color);
            }
            steps.push((
                "object.patch_state".to_owned(),
                json!({ "slide": t.slide, "object": object.id, "name": state, "patch": patch }),
            ));
            continue;
        }
        let Ok(before) = serde_json::to_value(&object.kind) else {
            continue;
        };
        let mut kind = before.clone();
        restyle(&mut kind, &object.kind, change);
        if kind != before {
            steps.push((
                "object.update".to_owned(),
                json!({ "slide": t.slide, "object": object.id, "kind": kind }),
            ));
        }
    }
    if !steps.is_empty() {
        editor.run_batch(&steps);
    }
}

/// `style` in another colour.
fn recolored(style: &TextStyle, color: &str) -> Json {
    let mut style = style.clone();
    style.color = Color(color.to_owned());
    serde_json::to_value(style).unwrap_or(Json::Null)
}

/// Write `look` into an object's kind.
fn restyle(json: &mut Json, kind: &ObjectKind, look: Look) {
    // A path keeps its fields one level down.
    let is_path = matches!(kind, ObjectKind::Path { .. });
    let at = if is_path && json.get("path").is_some() {
        &mut json["path"]
    } else {
        json
    };
    if let Some(fill) = look.fill {
        at["fill"] = match (kind, fill) {
            (_, Some(hex)) => json!(hex),
            (ObjectKind::Shape { .. } | ObjectKind::Button { .. }, None) => json!(CLEAR),
            (_, None) => Json::Null,
        };
        if !matches!(kind, ObjectKind::Text { .. }) {
            at["fill_style"] = Json::Null;
        }
    }
    if let Some(outline) = look.outline
        && !(is_path && outline.is_null())
    {
        at["outline"] = outline;
    }
    let Some(color) = look.text else {
        return;
    };
    match kind {
        ObjectKind::Text { style, .. } => at["style"] = recolored(style, &color),
        ObjectKind::Shape {
            text: Some(text), ..
        } => at["text"]["style"] = recolored(&text.style, &color),
        ObjectKind::Button { fill, style, .. } => {
            let style = style
                .clone()
                .unwrap_or_else(|| coursecraft_course::button_default_style(fill, None));
            at["style"] = recolored(&style, &color);
        }
        _ => {}
    }
}

fn set_fill(editor: &mut Editor, hex: Option<&str>) {
    apply(editor, RibbonMenu::Fill, |_, _| Look {
        fill: Some(hex.map(str::to_owned)),
        ..Look::default()
    });
}

/// Change each target's own outline; one without gets a 2 px line in the course accent first.
fn edit_outline(editor: &mut Editor, edit: impl Fn(&mut Json)) {
    let accent = editor.session.course.theme.accent.0.clone();
    apply(editor, RibbonMenu::Outline, |t, object| {
        let mut outline = shown_outline(t, object)
            .filter(|o| o.width > 0.0)
            .and_then(|o| serde_json::to_value(o).ok())
            .unwrap_or_else(|| json!({ "color": accent, "width": 2.0 }));
        edit(&mut outline);
        Look {
            outline: Some(outline),
            ..Look::default()
        }
    });
}

fn set_outline_color(editor: &mut Editor, hex: &str) {
    edit_outline(editor, |outline| {
        outline["color"] = json!(hex);
        // A plain colour picked here replaces the outline's gradient.
        outline["gradient"] = Json::Null;
    });
}

/// Shape Fill ▾ and Button Fill ▾.
fn fill_menu(editor: &mut Editor, ui: &mut Ui) {
    let Ok(t) = targets(editor, RibbonMenu::Fill) else {
        ui.close();
        return;
    };
    let current = shown_fill(&t);
    let has_fill = t.state.is_some() || t.objects.iter().any(|o| fill_of(&o.kind).is_some());
    if ui
        .add_enabled(has_fill, egui::Button::new(tl!("No Fill")))
        .on_disabled_hover_text(tl!("The selected objects have no fill"))
        .clicked()
    {
        set_fill(editor, None);
        ui.close();
    }
    if let Some(hex) = palette(ui, "fill", current.as_deref().unwrap_or_default()) {
        set_fill(editor, Some(&hex));
    }
    more_options(editor, ui, Section::ObjectStyle);
}

/// Shape Outline ▾.
fn outline_menu(editor: &mut Editor, ui: &mut Ui) {
    let Ok(t) = targets(editor, RibbonMenu::Outline) else {
        ui.close();
        return;
    };
    let current = t.objects.first().and_then(|o| shown_outline(&t, o));
    // A line is its outline: it always keeps one.
    let clearable = t
        .objects
        .iter()
        .any(|o| !matches!(o.kind, ObjectKind::Path { .. }) && shown_outline(&t, o).is_some());
    if ui
        .add_enabled(clearable, egui::Button::new(tl!("No Outline")))
        .on_disabled_hover_text(tl!("The selected objects have no outline to remove"))
        .clicked()
    {
        apply(editor, RibbonMenu::Outline, |_, object| Look {
            outline: (!matches!(object.kind, ObjectKind::Path { .. })).then_some(Json::Null),
            ..Look::default()
        });
        ui.close();
    }
    let hex = current
        .as_ref()
        .map(|o| o.color.0.clone())
        .unwrap_or_default();
    if let Some(hex) = palette(ui, "outline", &hex) {
        set_outline_color(editor, &hex);
    }
    ui.separator();
    if let Some(pick) = line_menus(ui, current.as_ref()) {
        edit_outline(editor, |outline| pick.write(outline));
    }
    more_options(editor, ui, Section::ObjectStyle);
}

/// A weight or dash picked in [`line_menus`].
pub(crate) enum LinePick {
    Weight(f32),
    Dash(&'static str),
}

impl LinePick {
    /// Write the pick into an outline.
    pub(crate) fn write(&self, outline: &mut Json) {
        match self {
            Self::Weight(weight) => outline["width"] = json!(weight),
            Self::Dash(dash) => {
                outline["dash"] = json!(dash);
                outline["dash_pattern"] = Json::Null;
            }
        }
    }
}

/// Weight ▸ and Dashes ▸ of an outline menu. A pick closes the menu.
pub(crate) fn line_menus(ui: &mut Ui, current: Option<&Outline>) -> Option<LinePick> {
    let mut picked = None;
    ui.menu_button(tl!("Weight"), |ui| {
        for weight in BORDER_WEIGHTS {
            let on = current.is_some_and(|o| (o.width - weight).abs() < 0.01);
            let label = crate::i18n::translate_with(
                "{n} px",
                &[("n", &crate::i18n::ltr(&weight.to_string()))],
            );
            if crate::widgets::radio(ui, on, label).clicked() {
                picked = Some(LinePick::Weight(weight));
                ui.close();
            }
        }
    });
    ui.menu_button(tl!("Dashes"), |ui| {
        for (style, name, value) in [
            (DashStyle::Solid, tl!("Solid"), "solid"),
            (DashStyle::Dash, tl!("Dashed"), "dash"),
            (DashStyle::Dot, tl!("Dotted"), "dot"),
            (DashStyle::DashDot, tl!("Dash and dot"), "dash_dot"),
        ] {
            let on = current.is_some_and(|o| o.dash == style);
            if crate::widgets::radio(ui, on, name).clicked() {
                picked = Some(LinePick::Dash(value));
                ui.close();
            }
        }
    });
    picked
}

/// The accent slots Quick Styles offers, one per column.
const STYLE_SLOTS: [ThemeColorSlot; 6] = [
    ThemeColorSlot::Accent,
    ThemeColorSlot::Accent2,
    ThemeColorSlot::Accent3,
    ThemeColorSlot::Accent4,
    ThemeColorSlot::Accent5,
    ThemeColorSlot::Accent6,
];

/// The rows of Quick Styles.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StyleRow {
    Solid,
    Soft,
    Outlined,
}

/// One tile of Quick Styles, worked out from a theme colour.
struct QuickStyle {
    fill: Option<Color32>,
    outline: Option<Color32>,
    text: Color32,
}

/// `a` moved `t` of the way to `b`.
fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0)).to_opaque()
}

/// The more readable of white and near-black on `fill`.
fn ink_on(fill: Color32) -> Color32 {
    let dark = Color32::from_rgb(0x1A, 0x1A, 0x1A);
    if coursecraft_render::contrast_ratio(Color32::WHITE, fill)
        >= coursecraft_render::contrast_ratio(dark, fill)
    {
        Color32::WHITE
    } else {
        dark
    }
}

/// `color` moved towards black or white until it reads on `background`.
fn readable_on(color: Color32, background: Color32) -> Color32 {
    let end = ink_on(background);
    (0..=10)
        .map(|step| blend(color, end, step as f32 / 10.0))
        .find(|c| coursecraft_render::contrast_ratio(*c, background) >= 4.5)
        .unwrap_or(end)
}

fn quick_style(row: StyleRow, accent: Color32, background: Color32) -> QuickStyle {
    match row {
        StyleRow::Solid => QuickStyle {
            fill: Some(accent),
            outline: None,
            text: ink_on(accent),
        },
        StyleRow::Soft => {
            let fill = blend(background, accent, 0.2);
            QuickStyle {
                fill: Some(fill),
                outline: Some(accent),
                text: readable_on(accent, fill),
            }
        }
        StyleRow::Outlined => QuickStyle {
            fill: None,
            outline: Some(accent),
            text: readable_on(accent, background),
        },
    }
}

/// Quick Styles ▾: a tile per theme accent, filled, soft and outlined.
fn quick_styles_menu(editor: &mut Editor, ui: &mut Ui) {
    let theme = &editor.session.course.theme;
    let parse = |hex: &str| {
        coursecraft_render::parse_color(&Color(hex.to_owned())).unwrap_or(Color32::GRAY)
    };
    let background = parse(&theme.effective_slot(ThemeColorSlot::Background).0);
    let accents: Vec<(&'static str, Color32)> = STYLE_SLOTS
        .iter()
        .map(|slot| {
            (
                crate::theme_dialog::slot_label(*slot),
                parse(&theme.effective_slot(*slot).0),
            )
        })
        .collect();
    let mut picked = None;
    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
    for (row, name) in [
        (StyleRow::Solid, "{color}, filled"),
        (StyleRow::Soft, "{color}, soft fill and outline"),
        (StyleRow::Outlined, "{color}, outline only"),
    ] {
        ui.horizontal(|ui| {
            for (slot, accent) in &accents {
                let style = quick_style(row, *accent, background);
                let name = craft_i18n::fmt(tl!(name), &[("color", *slot)]);
                if style_tile(ui, &style, background, &name).clicked() {
                    picked = Some(style);
                }
            }
        });
    }
    if let Some(style) = picked {
        let hex = crate::properties::color_to_hex;
        apply(editor, RibbonMenu::QuickStyles, |_, _| Look {
            fill: Some(style.fill.map(hex)),
            outline: Some(
                style
                    .outline
                    .map_or(Json::Null, |c| json!({ "color": hex(c), "width": 2.0 })),
            ),
            text: Some(hex(style.text)),
        });
        ui.close();
    }
    more_options(editor, ui, Section::ObjectStyle);
}

/// A tile that shows the style on the theme's background.
fn style_tile(ui: &mut Ui, style: &QuickStyle, background: Color32, name: &str) -> egui::Response {
    let p = coursecraft_render::palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 34.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
    let border = if resp.hovered() { p.accent } else { p.border };
    ui.painter().rect(
        rect,
        radius,
        background,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let swatch = rect.shrink2(vec2(6.0, 6.0));
    ui.painter().rect(
        swatch,
        CornerRadius::same(3),
        style.fill.unwrap_or(Color32::TRANSPARENT),
        style.outline.map_or(Stroke::NONE, |c| Stroke::new(1.5, c)),
        StrokeKind::Inside,
    );
    ui.painter().text(
        swatch.center(),
        Align2::CENTER_CENTER,
        "Abc",
        FontId::proportional(11.0),
        style.text,
    );
    crate::widgets::paint_focus_ring(ui, rect, radius, &resp);
    crate::widgets::with_pointer(resp, true).on_hover_text(name)
}

// ---------------------------------------------------------------------------
// Background Styles
// ---------------------------------------------------------------------------

/// Give every selected slide (or the master being edited) this background, or the theme's, as
/// one undo step.
pub(crate) fn set_background(editor: &mut Editor, hex: Option<&str>) {
    let slides = if editor.selection.also_slides.is_empty() {
        vec![editor.selection.slide.clone()]
    } else {
        editor.selected_slides_in_order()
    };
    let mut steps: Vec<(String, Json)> = slides
        .into_iter()
        .map(|slide| {
            let mut params = json!({ "slide": slide, "background": hex, "fill_style": null });
            if hex.is_none() {
                // Back to the theme: the slide's own layers go too. A colour keeps them over it.
                params["layers"] = Json::Null;
            }
            ("slide.set_background".to_owned(), params)
        })
        .collect();
    if steps.len() > 1 {
        editor.run_batch(&steps);
    } else if let Some((id, params)) = steps.pop() {
        editor.run(&id, params);
    }
}

/// Background Styles ▾: the theme's own background, tones of its colours and the palette.
fn background_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        ui.close();
        return;
    };
    let own = slide.background.as_ref().map(|c| c.0.clone());
    // Any selected slide with a background of its own can go back to the theme's.
    let has_own = std::iter::once(slide)
        .chain(
            editor
                .selection
                .also_slides
                .iter()
                .filter_map(|id| editor.session.course.slide(id)),
        )
        .any(|s| {
            s.background.is_some() || s.background_fill.is_some() || !s.background_layers.is_empty()
        });
    let theme = &editor.session.course.theme;
    let parse = |slot: ThemeColorSlot| {
        coursecraft_render::parse_color(&theme.effective_slot(slot)).unwrap_or(Color32::GRAY)
    };
    let background = parse(ThemeColorSlot::Background);
    let tiles: Vec<(ThemeColorSlot, Color32)> = [
        ThemeColorSlot::Background,
        ThemeColorSlot::Background2,
        ThemeColorSlot::Text,
        ThemeColorSlot::Text2,
    ]
    .into_iter()
    .map(|slot| (slot, parse(slot)))
    .collect();
    let soft: Vec<(ThemeColorSlot, Color32)> = [
        ThemeColorSlot::Accent,
        ThemeColorSlot::Accent2,
        ThemeColorSlot::Accent3,
        ThemeColorSlot::Accent4,
    ]
    .into_iter()
    .map(|slot| (slot, blend(background, parse(slot), 0.2)))
    .collect();
    let mut picked: Option<String> = None;
    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
    for (row, name) in [(tiles, "{color}"), (soft, "{color}, soft")] {
        ui.horizontal(|ui| {
            for (slot, color) in row {
                let label = craft_i18n::fmt(
                    tl!(name),
                    &[("color", crate::theme_dialog::slot_label(slot))],
                );
                let style = QuickStyle {
                    fill: None,
                    outline: None,
                    text: ink_on(color),
                };
                if style_tile(ui, &style, color, &label).clicked() {
                    picked = Some(crate::properties::color_to_hex(color));
                }
            }
        });
    }
    if let Some(hex) = picked {
        set_background(editor, Some(&hex));
        ui.close();
    }
    if ui
        .add_enabled(has_own, egui::Button::new(tl!("Use theme background")))
        .on_disabled_hover_text(tl!("This slide already uses the theme background"))
        .clicked()
    {
        set_background(editor, None);
        ui.close();
    }
    ui.menu_button(tl!("Other colour"), |ui| {
        if let Some(hex) = palette(ui, "background", own.as_deref().unwrap_or_default()) {
            set_background(editor, Some(&hex));
        }
    });
    more_options(editor, ui, Section::SlideBackground);
}

// ---------------------------------------------------------------------------
// Question Banks and Play Video
// ---------------------------------------------------------------------------

/// Question Banks ▾: a new bank, and what each bank can do.
fn banks_menu(editor: &mut Editor, ui: &mut Ui) {
    let mut run: Option<(&'static str, Json)> = None;
    if ui.button(tl!("New Question Bank")).clicked() {
        run = Some(("bank.create", json!({})));
        ui.close();
    }
    let banks: Vec<(String, String)> = editor
        .session
        .course
        .banks
        .iter()
        .map(|bank| (bank.id.clone(), bank.title.clone()))
        .collect();
    if !banks.is_empty() {
        ui.separator();
    }
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .show(ui, |ui| {
            for (id, title) in &banks {
                ui.menu_button(title, |ui| {
                    if ui.button(tl!("Add question")).clicked() {
                        run = Some(("bank.add_question", json!({ "bank": id })));
                        ui.close();
                    }
                    if ui.button(tl!("Draw from this bank")).clicked() {
                        run = Some(("draw.insert", crate::slides::draw_insert_params(editor, id)));
                        ui.close();
                    }
                });
            }
        });
    let Some((command, params)) = run else {
        return;
    };
    // The slides panel lists the banks: show what was just made.
    let bank = params.get("bank").and_then(Json::as_str).map(str::to_owned);
    if let Some(result) = editor.run(command, params) {
        let opened = if command == "bank.create" {
            result.get("id").and_then(Json::as_str).map(str::to_owned)
        } else {
            bank.filter(|_| command == "bank.add_question")
        };
        if let Some(id) = opened
            && !editor.ui.bank_expanded.contains(&id)
        {
            editor.ui.bank_expanded.push(id);
        }
    }
}

/// The one selected video: slide, object, whether it starts by itself, whether it is locked.
fn video(editor: &Editor) -> Option<(String, String, bool, bool)> {
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let ids = editor.selection.ids();
    let [id] = ids.as_slice() else {
        return None;
    };
    let (object, _) = slide.object(id)?;
    match &object.kind {
        ObjectKind::Video { autoplay, .. } => Some((
            slide.id.clone(),
            object.id.clone(),
            *autoplay,
            object.locked,
        )),
        _ => None,
    }
}

/// Play Video ▾.
fn play_video_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some((slide, object, autoplay, _)) = video(editor) else {
        ui.close();
        return;
    };
    for (choice, label) in [
        (true, tl!("Automatically")),
        (false, tl!("When clicked or triggered")),
    ] {
        if crate::widgets::radio(ui, autoplay == choice, label).clicked() {
            if autoplay != choice {
                editor.run(
                    "object.set_media",
                    json!({ "slide": slide, "object": object, "autoplay": choice }),
                );
            }
            ui.close();
        }
    }
}
