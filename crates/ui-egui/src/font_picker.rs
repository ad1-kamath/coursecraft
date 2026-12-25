//! Font picker popup for the text Format panel.
//!
//! Renders a single virtualised vertical scroll list with a sticky search bar
//! at the top, "In this course", "Recent", and "On this computer" (A–Z)
//! sections, and a pinned "Add font…" button at the bottom.

use std::collections::{BTreeSet, HashSet};

use coursecraft_render::{CONTROL_COMPACT, RADIUS_SM, SIZE_BODY, SIZE_SMALL, palette};
use egui::{
    Align, CornerRadius, FontId, Key, Popup, PopupCloseBehavior, Response, Sense, Stroke,
    StrokeKind, TextEdit, Ui, pos2, vec2,
};

/// Fixed popup width in points.
pub const FONT_PICKER_WIDTH: f32 = 380.0;
/// Maximum popup height in points (clamped to the window).
pub const FONT_PICKER_MAX_HEIGHT: f32 = 520.0;
/// Maximum number of recently picked fonts remembered in the session.
const MAX_RECENT_FONTS: usize = 8;

/// Persistent UI state for one font picker instance.
#[derive(Debug, Clone, Default)]
pub struct FontPickerState {
    expanded: BTreeSet<String>,
    pub was_open: bool,
    pub highlighted: Option<usize>,
    pub last_query: String,
    pub pending_scroll_offset: Option<f32>,
    pub scroll_apply_frames: u8,
    pub visible_range: std::ops::Range<usize>,
    /// The frame [`show_font_list`] last drew the list in.
    pub shown_frame: Option<u64>,
}

/// Which section a font row belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontSection {
    Course,
    Recent,
    System,
}

/// One virtualised row inside the font picker scroll area.
#[derive(Debug, Clone)]
enum FontRow {
    Header(&'static str),
    Font {
        name: String,
        /// What the row shows when it is not the family name (Theme Fonts rows).
        label: Option<String>,
        section: FontSection,
        embedding_restricted: bool,
        is_current: bool,
        weight: Option<u16>,
        is_weight_child: bool,
        expandable: bool,
        expanded: bool,
    },
    Status(&'static str),
}

/// Outcome of showing the font picker for one frame.
#[derive(Debug, Clone)]
pub enum FontPickerAction {
    /// A course or recent font already available (or Inter) was chosen.
    PickCourseOrRecent { family: String, weight: Option<u16> },
    /// An installed system font was chosen and must be embedded/applied.
    PickSystem { family: String, weight: Option<u16> },
    /// User clicked "Add font…".
    AddFont,
}

/// Character style fields for a family pick. Omit the weight fields for a family row.
pub(crate) fn font_fields(family: &str, weight: Option<u16>) -> serde_json::Value {
    match weight {
        Some(w) => serde_json::json!({ "font": family, "weight": w, "bold": w >= 600 }),
        None => serde_json::json!({ "font": family }),
    }
}

/// The font name the UI shows for a stored font family. The legacy default
/// "Open Sans" renders in Inter, so the ribbon, the inspector and every font
/// list show "Inter" for it, unless the course holds real Open Sans faces (#35).
#[must_use]
pub fn displayed_font(stored: &str) -> String {
    if coursecraft_render::is_legacy_default_font(stored) {
        "Inter".to_owned()
    } else {
        stored.to_owned()
    }
}

/// The font name shown in a closed font control: `Family Weight` for
/// non-Regular weights in [`PICKER_WEIGHT_NAMES`], or plain `Family` for
/// `None` / `Some(400)` / unknown weights.
#[must_use]
pub(crate) fn displayed_font_with_weight(family: &str, weight: Option<u16>) -> String {
    if family.is_empty() {
        return String::new();
    }
    let family = displayed_font(family);
    let Some(weight) = weight.filter(|&w| w != 400) else {
        return family;
    };
    let Some((_, weight_name)) = PICKER_WEIGHT_NAMES.iter().find(|&&(w, _)| w == weight) else {
        return family;
    };
    let translated_weight = crate::tc!("font weight", weight_name);
    let lower = family.to_lowercase();
    if lower.ends_with(&format!(" {}", weight_name.to_lowercase()))
        || lower.ends_with(&format!(" {}", translated_weight.to_lowercase()))
    {
        return family;
    }
    craft_i18n::fmt(
        tl!("{family} {weight}"),
        &[("family", &family), ("weight", translated_weight)],
    )
}

/// The course theme's `(heading, body)` fonts, for the "Theme Fonts" section.
fn theme_fonts_id() -> egui::Id {
    egui::Id::unique("font_picker_theme_fonts")
}

/// Store the theme's heading and body fonts for every font list to read.
pub(crate) fn publish_theme_fonts(ctx: &egui::Context, theme: &coursecraft_course::Theme) {
    ctx.data_mut(|d| d.insert_temp(theme_fonts_id(), theme.clone()));
}

/// The `(label, family)` rows of the "Theme Fonts" section: the heading font,
/// then the body font. Empty when the theme has no usable font name.
pub(crate) fn theme_font_rows(heading: &str, body: &str) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    for (name, role) in [(heading, tl!("Headings")), (body, tl!("Body"))] {
        let name = name.trim();
        if !name.is_empty() {
            rows.push((
                crate::i18n::translate_with("{name} ({role})", &[("name", name), ("role", role)]),
                name.to_owned(),
            ));
        }
    }
    rows
}

/// Record a chosen font family in `recent_fonts` (newest first, deduplicated).
pub fn remember_recent_font(recent_fonts: &mut Vec<String>, family: &str) {
    let trimmed = family.trim();
    if trimmed.is_empty() {
        return;
    }
    recent_fonts.retain(|f| !f.eq_ignore_ascii_case(trimmed));
    recent_fonts.insert(0, trimmed.to_owned());
    recent_fonts.truncate(MAX_RECENT_FONTS);
}

fn combo_button(ui: &mut Ui, shown_font: &str, selected_font: FontId) -> Response {
    let width = ui.available_width().max(48.0);
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, CONTROL_COMPACT.max(24.0)), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::ComboBox,
            true,
            craft_i18n::fmt(crate::tl!("Font {name}"), &[("name", shown_font)]),
        )
    });
    let p = palette(ui.ctx());
    let fill = if response.hovered() { p.hover } else { p.input };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(RADIUS_SM as u8), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(RADIUS_SM as u8),
        Stroke::new(1.0, p.border_strong),
        StrokeKind::Inside,
    );

    let text_max_w = (rect.width() - 26.0).max(8.0);
    let mut job = egui::text::LayoutJob::single_section(
        shown_font.to_owned(),
        egui::TextFormat {
            font_id: selected_font,
            color: p.text,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: text_max_w,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = ui.painter().layout_job(job);
    let elided = galley.elided;
    ui.painter().galley(
        pos2(rect.left() + 8.0, rect.center().y - galley.size().y * 0.5),
        galley,
        p.text,
    );

    // Small downward triangle indicator on the right.
    let cx = rect.right() - 10.0;
    let cy = rect.center().y;
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            pos2(cx - 3.5, cy - 1.5),
            pos2(cx + 3.5, cy - 1.5),
            pos2(cx, cy + 2.5),
        ],
        p.text_secondary,
        Stroke::NONE,
    ));

    crate::widgets::paint_focus_ring(ui, rect, CornerRadius::same(RADIUS_SM as u8), &response);
    let response = crate::widgets::with_pointer(response, true);
    if elided {
        response.on_hover_text(shown_font)
    } else {
        response
    }
}

const PICKER_WEIGHT_NAMES: [(u16, &str); 9] = [
    (100, "Thin"),
    (200, "ExtraLight"),
    (300, "Light"),
    (400, "Regular"),
    (500, "Medium"),
    (600, "SemiBold"),
    (700, "Bold"),
    (800, "ExtraBold"),
    (900, "Black"),
];

#[allow(clippy::too_many_arguments)]
fn build_rows(
    ctx: &egui::Context,
    theme_fonts: Option<&coursecraft_course::Theme>,
    shown_font: &str,
    current_weight: Option<u16>,
    include_weights: bool,
    font_families: &[String],
    recent_fonts: &[String],
    system_fonts: Option<&[crate::SystemFontChoice]>,
    query: &str,
    expanded_families: &BTreeSet<String>,
) -> Vec<FontRow> {
    let needle = query.trim().to_lowercase();
    let matches = |name: &str| needle.is_empty() || name.to_lowercase().contains(&needle);
    let restricted: HashSet<_> = system_fonts
        .into_iter()
        .flatten()
        .filter(|choice| choice.embedding_restricted)
        .map(|choice| choice.name.to_ascii_lowercase())
        .collect();

    let mut rows = Vec::new();
    if let Some(theme) = theme_fonts {
        let heading = theme.heading_font_or_body();
        let body = theme.font.as_str();
        let weights = [
            (
                heading,
                theme.heading_font_weight.filter(|_| include_weights),
            ),
            (body, theme.font_weight.filter(|_| include_weights)),
        ]
        .into_iter()
        .filter_map(|(name, weight)| (!name.trim().is_empty()).then_some(weight));
        let mut theme_rows = theme_font_rows(heading, body)
            .into_iter()
            .zip(weights)
            .filter(|((label, name), _)| matches(label) || matches(name))
            .map(|((label, name), weight)| FontRow::Font {
                embedding_restricted: restricted.contains(&name.to_ascii_lowercase()),
                name,
                label: Some(label),
                section: FontSection::Course,
                is_current: false,
                weight,
                is_weight_child: false,
                expandable: false,
                expanded: false,
            })
            .peekable();
        if theme_rows.peek().is_some() {
            rows.push(FontRow::Header(tl!("Theme Fonts")));
            rows.extend(theme_rows);
        }
    }

    let mut add_section = |section, title, families: Vec<&str>| {
        let start = rows.len();
        rows.push(FontRow::Header(title));
        for name in families {
            let key = name.to_lowercase();
            let is_current = name.eq_ignore_ascii_case(shown_font);
            let embedding_restricted = restricted.contains(&name.to_ascii_lowercase());
            let mut weights = if include_weights {
                coursecraft_render::font_weights(ctx, name, false)
            } else {
                Vec::new()
            };
            if include_weights && weights.is_empty() {
                weights = coursecraft_render::font_weights(ctx, name, true);
            }
            let has_weights = weights.iter().any(|&w| w != 400 && w != 700);
            let expandable = has_weights && needle.is_empty();
            let expanded = expandable && expanded_families.contains(&key);
            let children: Vec<_> = if has_weights && (expanded || !needle.is_empty()) {
                PICKER_WEIGHT_NAMES
                    .iter()
                    .filter(|(w, _)| weights.contains(w))
                    .filter_map(|&(weight, weight_name)| {
                        let label = craft_i18n::fmt(
                            tl!("{family} {weight}"),
                            &[
                                ("family", name),
                                ("weight", crate::tc!("font weight", weight_name)),
                            ],
                        );
                        matches(&label).then(|| FontRow::Font {
                            name: name.to_owned(),
                            label: Some(label),
                            section,
                            embedding_restricted,
                            is_current: is_current && current_weight == Some(weight),
                            weight: Some(weight),
                            is_weight_child: true,
                            expandable: false,
                            expanded: false,
                        })
                    })
                    .collect()
            } else {
                Vec::new()
            };
            if key.contains(&needle) {
                let child_is_current = children.iter().any(|row| {
                    matches!(
                        row,
                        FontRow::Font {
                            is_current: true,
                            ..
                        }
                    )
                });
                rows.push(FontRow::Font {
                    name: name.to_owned(),
                    label: None,
                    section,
                    embedding_restricted,
                    is_current: is_current && !child_is_current,
                    weight: None,
                    is_weight_child: false,
                    expandable,
                    expanded,
                });
            }
            rows.extend(children);
        }
        if rows.len() == start + 1 {
            rows.pop();
        }
    };

    let mut course_keys = HashSet::from(["inter".to_owned()]);
    let course_names = std::iter::once("Inter")
        .chain(font_families.iter().map(String::as_str).filter(|family| {
            !coursecraft_render::is_legacy_default_font(family)
                && course_keys.insert(family.to_ascii_lowercase())
        }))
        .collect();
    add_section(FontSection::Course, tl!("In this course"), course_names);
    add_section(
        FontSection::Recent,
        tl!("Recent"),
        recent_fonts.iter().map(String::as_str).collect(),
    );
    let system_title = tl!("On this computer");
    match system_fonts {
        None => {
            rows.push(FontRow::Header(system_title));
            rows.push(FontRow::Status(tl!("Loading fonts…")));
        }
        Some([]) => {
            rows.push(FontRow::Header(system_title));
            rows.push(FontRow::Status(tl!("Not available here")));
        }
        Some(choices) => {
            let mut names: Vec<&str> = choices
                .iter()
                .map(|choice| choice.name.as_str())
                .filter(|name| !course_keys.contains(&name.to_ascii_lowercase()))
                .collect();
            names.sort_by_cached_key(|name| name.to_lowercase());
            add_section(FontSection::System, system_title, names);
        }
    }

    if rows.is_empty() {
        rows.push(FontRow::Status(tl!("No matching fonts")));
    }
    rows
}

fn is_font_row(row: &FontRow) -> bool {
    matches!(row, FontRow::Font { .. })
}

fn next_font_row(rows: &[FontRow], from: Option<usize>, delta: isize) -> Option<usize> {
    if rows.is_empty() {
        return None;
    }
    if delta >= 0 {
        let start = from.map_or(0, |i| i.saturating_add(1));
        (start..rows.len())
            .find(|&i| is_font_row(&rows[i]))
            .or(from)
    } else {
        let end = from.unwrap_or(rows.len()).min(rows.len());
        (0..end).rfind(|&i| is_font_row(&rows[i])).or(from)
    }
}

fn preview_font_for_row(ctx: &egui::Context, name: &str, weight: Option<u16>) -> FontId {
    coursecraft_render::slide_font_weighted_loaded(
        ctx,
        Some(name),
        weight.unwrap_or(400),
        false,
        SIZE_BODY,
    )
    .unwrap_or_else(|| FontId::proportional(SIZE_BODY))
}

fn pick_row(
    ctx: &egui::Context,
    row: &FontRow,
    font_families: &[String],
    recent_fonts: &mut Vec<String>,
) -> Option<FontPickerAction> {
    let FontRow::Font {
        name,
        weight,
        section,
        ..
    } = row
    else {
        return None;
    };
    remember_recent_font(recent_fonts, name);
    let family = name.clone();
    let weight = *weight;
    Some(
        if *section != FontSection::System
            && (name.eq_ignore_ascii_case("Inter")
                || (font_families.iter().any(|f| f.eq_ignore_ascii_case(name))
                    && weight
                        .is_none_or(|w| coursecraft_render::course_has_font_weight(ctx, name, w))))
        {
            FontPickerAction::PickCourseOrRecent { family, weight }
        } else {
            FontPickerAction::PickSystem { family, weight }
        },
    )
}

fn toggle_family(
    state: &mut FontPickerState,
    name: &str,
    section: FontSection,
    expand: bool,
    rebuild: impl FnOnce(&BTreeSet<String>) -> Vec<FontRow>,
) -> Vec<FontRow> {
    if expand {
        state.expanded.insert(name.to_lowercase());
    } else {
        state.expanded.remove(&name.to_lowercase());
    }
    let rows = rebuild(&state.expanded);
    state.highlighted = rows.iter().position(|row| {
        matches!(row, FontRow::Font { name: family, section: group, weight: None, label: None, .. }
            if family == name && *group == section)
    });
    rows
}

/// Render the Font picker button and its large, single-scroll popup.
#[allow(clippy::too_many_arguments)]
pub fn show_font_picker(
    ui: &mut Ui,
    id_prefix: &str,
    shown_font: &str,
    current_weight: Option<u16>,
    include_weights: bool,
    font_families: &[String],
    recent_fonts: &mut Vec<String>,
    system_fonts: Option<&[crate::SystemFontChoice]>,
    system_fonts_list_requested: &mut bool,
    search_query: &mut String,
    font_requests: &mut Vec<crate::EditorRequest>,
) -> Option<FontPickerAction> {
    let selected_font = preview_font_for_row(ui.ctx(), shown_font, current_weight);
    let button_label = if include_weights
        && !shown_font.is_empty()
        && crate::i18n::strip_rlm(shown_font) != crate::i18n::strip_rlm(tl!("Mixed"))
    {
        displayed_font_with_weight(shown_font, current_weight)
    } else {
        shown_font.to_owned()
    };
    let button_resp = combo_button(ui, &button_label, selected_font);
    let popup_id = ui.make_persistent_id(("prop_font_popup", id_prefix));
    let state_id = ui.make_persistent_id(("prop_font_picker_state", id_prefix));
    let is_open = Popup::is_id_open(ui.ctx(), popup_id);

    let mut state: FontPickerState = ui.ctx().data(|d| d.get_temp(state_id)).unwrap_or_default();

    let just_opened = !state.was_open && is_open;
    let just_closed = state.was_open && !is_open;
    state.was_open = is_open;

    if just_opened || just_closed {
        search_query.clear();
        state.highlighted = None;
        state.last_query.clear();
        state.pending_scroll_offset = None;
        state.scroll_apply_frames = 0;
    }

    let mut action: Option<FontPickerAction> = None;

    Popup::menu(&button_resp)
        .id(popup_id)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            action = font_list_body(
                ui,
                id_prefix,
                &mut state,
                just_opened,
                shown_font,
                current_weight,
                include_weights,
                font_families,
                recent_fonts,
                system_fonts,
                system_fonts_list_requested,
                search_query,
                font_requests,
            );
        });

    ui.ctx().data_mut(|d| d.insert_temp(state_id, state));
    action
}

/// The picker's list (search, course, recent and installed fonts, Add font…)
/// inside another control's popup, such as the ribbon's Font box. The popup
/// closes on a pick.
#[allow(clippy::too_many_arguments)]
pub fn show_font_list(
    ui: &mut Ui,
    id_prefix: &str,
    shown_font: &str,
    current_weight: Option<u16>,
    font_families: &[String],
    recent_fonts: &mut Vec<String>,
    system_fonts: Option<&[crate::SystemFontChoice]>,
    system_fonts_list_requested: &mut bool,
    search_query: &mut String,
    font_requests: &mut Vec<crate::EditorRequest>,
) -> Option<FontPickerAction> {
    let state_id = egui::Id::unique(("font_list_state", id_prefix));
    let mut state: FontPickerState = ui.ctx().data(|d| d.get_temp(state_id)).unwrap_or_default();
    let frame = ui.ctx().cumulative_frame_nr();
    // Not drawn last frame: the popup has just opened.
    let just_opened = state
        .shown_frame
        .is_none_or(|f| f.saturating_add(1) < frame);
    state.shown_frame = Some(frame);
    if just_opened {
        search_query.clear();
        state.highlighted = None;
        state.last_query.clear();
        state.pending_scroll_offset = None;
        state.scroll_apply_frames = 0;
    }
    let action = font_list_body(
        ui,
        id_prefix,
        &mut state,
        just_opened,
        shown_font,
        current_weight,
        true,
        font_families,
        recent_fonts,
        system_fonts,
        system_fonts_list_requested,
        search_query,
        font_requests,
    );
    ui.ctx().data_mut(|d| d.insert_temp(state_id, state));
    action
}

/// The inside of the font popup, shared by [`show_font_picker`] and [`show_font_list`].
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn font_list_body(
    ui: &mut Ui,
    id_prefix: &str,
    state: &mut FontPickerState,
    just_opened: bool,
    shown_font: &str,
    current_weight: Option<u16>,
    include_weights: bool,
    font_families: &[String],
    recent_fonts: &mut Vec<String>,
    system_fonts: Option<&[crate::SystemFontChoice]>,
    system_fonts_list_requested: &mut bool,
    search_query: &mut String,
    font_requests: &mut Vec<crate::EditorRequest>,
) -> Option<FontPickerAction> {
    let mut action: Option<FontPickerAction> = None;
    if system_fonts.is_none() && !*system_fonts_list_requested {
        *system_fonts_list_requested = true;
        font_requests.push(crate::EditorRequest::ListSystemFonts);
    }

    let screen = ui.ctx().content_rect();
    let popup_w = FONT_PICKER_WIDTH.min((screen.width() - 16.0).max(220.0));
    let popup_max_h = FONT_PICKER_MAX_HEIGHT.min((screen.height() - 16.0).max(200.0));
    ui.set_min_width(popup_w);
    ui.set_max_width(popup_w);
    ui.set_max_height(popup_max_h);

    // Let the search field handle cursor movement whenever it contains text.
    let (left, right) =
        if include_weights && search_query.is_empty() && ui.input(|i| i.modifiers.is_none()) {
            ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, Key::ArrowLeft),
                    i.consume_key(egui::Modifiers::NONE, Key::ArrowRight),
                )
            })
        } else {
            (false, false)
        };
    // Sticky search field at the top.
    let search_resp = crate::widgets::text_field(
        ui,
        TextEdit::singleline(search_query)
            .align(egui::Align2::LEFT_CENTER)
            .hint_text(tl!("Search fonts"))
            .desired_width(f32::INFINITY)
            .id_salt(("font_picker_search", id_prefix)),
    );
    if just_opened {
        search_resp.request_focus();
    }
    ui.add_space(4.0);

    let theme_fonts: Option<coursecraft_course::Theme> =
        ui.ctx().data(|d| d.get_temp(theme_fonts_id()));
    let ctx = ui.ctx().clone();
    let rebuild = |recent_fonts: &[String], expanded: &BTreeSet<String>| {
        build_rows(
            &ctx,
            theme_fonts.as_ref(),
            shown_font,
            current_weight,
            include_weights,
            font_families,
            recent_fonts,
            system_fonts,
            search_query,
            expanded,
        )
    };
    let mut rows = rebuild(recent_fonts, &state.expanded);
    let row_height = 24.0;
    let row_stride = row_height + ui.spacing().item_spacing.y;
    // Reserve vertical space for sticky search (~28px), spacing (4px),
    // bottom separator + "Add font…" button (~34px), and popup margins (~18px).
    let scroll_max_h = (popup_max_h - 84.0).max(100.0);

    if just_opened {
        let current_idx = rows
            .iter()
            .position(|r| {
                matches!(
                    r,
                    FontRow::Font {
                        is_current: true,
                        ..
                    }
                )
            })
            .or_else(|| rows.iter().position(is_font_row));
        state.highlighted = current_idx;
        state.last_query = search_query.clone();
        if let Some(idx) = current_idx {
            #[allow(clippy::cast_precision_loss)]
            let center_y = idx as f32 * row_stride;
            state.pending_scroll_offset =
                Some((center_y - (scroll_max_h - row_stride) * 0.5).max(0.0));
            // Apply for 2 frames so ScrollArea has content_size on frame 2.
            state.scroll_apply_frames = 2;
        }
    } else if *search_query != state.last_query {
        state.last_query = search_query.clone();
        state.highlighted = rows.iter().position(is_font_row);
        state.pending_scroll_offset = Some(0.0);
        state.scroll_apply_frames = 1;
    }

    // Keyboard navigation: Esc closes, Up/Down move highlight, Enter picks.
    let (esc, down, up, enter) = ui.input(|i| {
        (
            i.key_pressed(Key::Escape),
            i.key_pressed(Key::ArrowDown),
            i.key_pressed(Key::ArrowUp),
            i.key_pressed(Key::Enter),
        )
    });

    if esc {
        ui.close();
    } else {
        if down || up || left || right {
            search_resp.request_focus();
        }
        if down {
            let next = next_font_row(&rows, state.highlighted, 1);
            if let Some(idx) = next {
                state.highlighted = Some(idx);
                if idx >= state.visible_range.end {
                    #[allow(clippy::cast_precision_loss)]
                    let target = ((idx + 1) as f32 * row_stride - scroll_max_h).max(0.0);
                    state.pending_scroll_offset = Some(target);
                    state.scroll_apply_frames = 1;
                }
            }
        } else if up {
            let prev = next_font_row(&rows, state.highlighted, -1);
            if let Some(idx) = prev {
                state.highlighted = Some(idx);
                if idx < state.visible_range.start {
                    #[allow(clippy::cast_precision_loss)]
                    let target = idx as f32 * row_stride;
                    state.pending_scroll_offset = Some(target);
                    state.scroll_apply_frames = 1;
                }
            }
        }

        if (left || right)
            && let Some(idx) = state.highlighted
            && let Some(FontRow::Font {
                name,
                section,
                is_weight_child,
                expandable,
                expanded,
                ..
            }) = rows.get(idx)
        {
            if (right && *expandable && !expanded) || (left && (*expanded || *is_weight_child)) {
                rows = toggle_family(state, name, *section, right, |expanded| {
                    rebuild(recent_fonts, expanded)
                });
                if let Some(idx) = state.highlighted {
                    #[allow(clippy::cast_precision_loss)]
                    let target = (idx as f32 * row_stride - scroll_max_h * 0.5).max(0.0);
                    state.pending_scroll_offset = Some(target);
                    state.scroll_apply_frames = 1;
                }
            } else if right
                && *expanded
                && rows.get(idx + 1).is_some_and(|row| {
                    matches!(
                        row,
                        FontRow::Font {
                            is_weight_child: true,
                            ..
                        }
                    )
                })
            {
                state.highlighted = Some(idx + 1);
                if idx + 1 >= state.visible_range.end {
                    #[allow(clippy::cast_precision_loss)]
                    let target = ((idx + 2) as f32 * row_stride - scroll_max_h).max(0.0);
                    state.pending_scroll_offset = Some(target);
                    state.scroll_apply_frames = 1;
                }
            }
        }

        if enter
            && (search_resp.has_focus()
                || search_resp.lost_focus()
                || ui.memory(|m| m.focused().is_none()))
            && let Some(row) = state.highlighted.and_then(|idx| rows.get(idx))
            && let Some(picked) = pick_row(&ctx, row, font_families, recent_fonts)
        {
            action = Some(picked);
            ui.close();
        }
    }

    // One single virtualised vertical scroll area.
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt(("font_picker_scroll", id_prefix))
        .max_height(scroll_max_h)
        .auto_shrink([false, true]);
    if let Some(offset) = state.pending_scroll_offset {
        scroll = scroll.vertical_scroll_offset(offset);
        if state.scroll_apply_frames > 1 {
            state.scroll_apply_frames -= 1;
            ui.ctx().request_repaint();
        } else {
            state.pending_scroll_offset = None;
            state.scroll_apply_frames = 0;
        }
    }

    let mut toggle = None;
    let p = palette(ui.ctx());

    scroll.show_rows(ui, row_height, rows.len(), |ui, row_range| {
        state.visible_range = row_range.clone();
        let row_w = ui.available_width();
        for idx in row_range {
            let row = &rows[idx];
            match row {
                FontRow::Header(title) => {
                    let (rect, _) = ui.allocate_exact_size(vec2(row_w, row_height), Sense::hover());
                    let galley = ui.painter().layout_no_wrap(
                        (*title).to_owned(),
                        FontId::proportional(SIZE_SMALL),
                        p.text_secondary,
                    );
                    ui.painter().galley(
                        pos2(rect.left() + 6.0, rect.center().y - galley.size().y * 0.5),
                        galley,
                        p.text_secondary,
                    );
                }
                FontRow::Status(msg) => {
                    let (rect, _) = ui.allocate_exact_size(vec2(row_w, row_height), Sense::hover());
                    let galley = ui.painter().layout_no_wrap(
                        (*msg).to_owned(),
                        FontId::proportional(SIZE_SMALL),
                        p.text_secondary,
                    );
                    ui.painter().galley(
                        pos2(rect.left() + 8.0, rect.center().y - galley.size().y * 0.5),
                        galley,
                        p.text_secondary,
                    );
                }
                FontRow::Font {
                    name,
                    label,
                    section,
                    embedding_restricted,
                    is_current,
                    weight,
                    is_weight_child,
                    expandable,
                    expanded,
                } => {
                    let shown_name = label.as_ref().unwrap_or(name);
                    let (id, rect) = ui.allocate_space(vec2(row_w, row_height));
                    let mut select_rect = rect;
                    if *expandable {
                        let mut chevron = rect;
                        chevron.set_right(rect.left() + row_height);
                        select_rect.set_left(chevron.right());
                        let button = ui.interact(chevron, id.with("expand"), Sense::click());
                        let label = if *expanded {
                            tl!("Collapse weights for {family}")
                        } else {
                            tl!("Expand weights for {family}")
                        };
                        button.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                true,
                                craft_i18n::fmt(label, &[("family", name)]),
                            )
                        });
                        ui.ctx()
                            .accesskit_node_builder(button.id, |node| node.set_expanded(*expanded));
                        let c = chevron.center();
                        let points = if *expanded {
                            [
                                c + vec2(-4.0, -2.0),
                                c + vec2(0.0, 2.0),
                                c + vec2(4.0, -2.0),
                            ]
                        } else {
                            [
                                c + vec2(-2.0, -4.0),
                                c + vec2(2.0, 0.0),
                                c + vec2(-2.0, 4.0),
                            ]
                        };
                        if button.clicked() {
                            toggle = Some((name, *section, !expanded));
                            ui.ctx().request_repaint();
                        }
                        let button = crate::widgets::with_pointer(button, true);
                        ui.painter()
                            .add(egui::Shape::line(points.to_vec(), Stroke::new(1.5, p.text)));
                        crate::widgets::paint_focus_ring(
                            ui,
                            chevron,
                            CornerRadius::same(RADIUS_SM as u8),
                            &button,
                        );
                    }
                    let mut resp = ui.interact(select_rect, id, Sense::click());
                    resp.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::Button,
                            true,
                            *is_current,
                            craft_i18n::fmt(
                                crate::tl!("Font {name}"),
                                &[("name", shown_name.as_str())],
                            ),
                        )
                    });
                    ui.ctx()
                        .accesskit_node_builder(resp.id, |node| node.set_selected(*is_current));
                    let is_highlighted = state.highlighted == Some(idx);
                    // The current font is an accent tint with a left accent bar; the keyboard
                    // highlight and the pointer use the neutral hover tone, so both can show.
                    let row_radius = CornerRadius::same(RADIUS_SM as u8);
                    let hot = is_highlighted || resp.hovered();
                    if *is_current {
                        let fill = if hot {
                            crate::widgets::selected_hover_fill(&p)
                        } else {
                            p.accent_subtle
                        };
                        ui.painter().rect_filled(select_rect, row_radius, fill);
                        // A short accent mark at the left edge, centred on the row.
                        ui.painter().rect_filled(
                            egui::Rect::from_center_size(
                                pos2(rect.left() + 1.5, rect.center().y),
                                vec2(3.0, 14.0_f32.min(rect.height())),
                            ),
                            CornerRadius::same(2),
                            p.accent,
                        );
                    } else if hot {
                        ui.painter().rect_filled(
                            select_rect,
                            row_radius,
                            crate::widgets::hover_fill(ui, &p),
                        );
                    }
                    resp = crate::widgets::with_pointer(resp, true);

                    let badge_reserve = if *embedding_restricted { 68.0 } else { 12.0 };
                    let indent = if *is_weight_child && search_query.is_empty() {
                        row_height
                    } else {
                        0.0
                    };
                    let text_max_w = (select_rect.width() - badge_reserve - 8.0 - indent).max(20.0);
                    let font = preview_font_for_row(ui.ctx(), name, *weight);
                    let mut job = egui::text::LayoutJob::single_section(
                        shown_name.clone(),
                        egui::TextFormat {
                            font_id: font,
                            color: p.text,
                            ..Default::default()
                        },
                    );
                    job.wrap = egui::text::TextWrapping {
                        max_width: text_max_w,
                        max_rows: 1,
                        break_anywhere: true,
                        overflow_character: Some('…'),
                    };
                    let galley = ui.painter().layout_job(job);
                    let is_truncated = galley.elided;
                    ui.painter().galley(
                        pos2(
                            select_rect.left() + 8.0 + indent,
                            rect.center().y - galley.size().y * 0.5,
                        ),
                        galley,
                        p.text,
                    );
                    if is_truncated {
                        resp = resp.on_hover_text(shown_name.clone());
                    }

                    if *embedding_restricted {
                        let badge_galley = ui.painter().layout_no_wrap(
                            tl!("restricted").to_owned(),
                            FontId::proportional(SIZE_SMALL),
                            p.text_secondary,
                        );
                        ui.painter().galley(
                            pos2(
                                rect.right() - badge_galley.size().x - 8.0,
                                rect.center().y - badge_galley.size().y * 0.5,
                            ),
                            badge_galley,
                            p.text_secondary,
                        );
                    }

                    if resp.clicked() {
                        action = pick_row(&ctx, row, font_families, recent_fonts);
                        ui.close();
                    }
                }
            }
        }
    });

    // Pinned footer outside the scroll area.
    if let Some((name, section, expand)) = toggle {
        toggle_family(state, name, section, expand, |expanded| {
            rebuild(recent_fonts, expanded)
        });
        search_resp.request_focus();
    }
    ui.separator();
    ui.horizontal(|ui| {
        if ui.button(tl!("Add font…")).clicked() {
            action = Some(FontPickerAction::AddFont);
            ui.close();
        }
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                egui::RichText::new(tl!("↑↓ Enter  Esc"))
                    .size(SIZE_SMALL)
                    .color(p.text_secondary),
            );
        });
    });
    action
}

#[cfg(test)]
mod row_tests {
    use super::*;

    fn current_rows(rows: &[FontRow]) -> Vec<(Option<String>, String)> {
        rows.iter()
            .filter_map(|r| match r {
                FontRow::Font {
                    name,
                    label,
                    is_current: true,
                    ..
                } => Some((label.clone(), name.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn only_the_named_font_row_is_current() {
        let theme = coursecraft_course::Theme::default();
        let rows = build_rows(
            &egui::Context::default(),
            Some(&theme),
            "Inter",
            None,
            true,
            &[],
            &[],
            None,
            "",
            &BTreeSet::new(),
        );
        let current = current_rows(&rows);
        assert_eq!(current, vec![(None, "Inter".to_owned())]);
    }

    #[test]
    fn open_sans_displays_as_inter() {
        assert_eq!(displayed_font("Open Sans"), "Inter");
        assert_eq!(displayed_font("open sans"), "Inter");
        assert_eq!(displayed_font("Georgia"), "Georgia");
    }

    #[test]
    fn m100_51_theme_font_rows_omit_weight_when_weights_disabled() {
        let theme = coursecraft_course::Theme {
            font: "Inter".into(),
            font_weight: Some(300),
            heading_font: Some("Montserrat".into()),
            heading_font_weight: Some(800),
            ..Default::default()
        };
        let rows = build_rows(
            &egui::Context::default(),
            Some(&theme),
            "Inter",
            None,
            false,
            &[],
            &[],
            None,
            "",
            &BTreeSet::new(),
        );
        let theme_weights: Vec<_> = rows
            .iter()
            .filter_map(|row| match row {
                FontRow::Font {
                    label: Some(label),
                    weight,
                    is_weight_child,
                    ..
                } => Some((label.as_str(), *weight, *is_weight_child)),
                _ => None,
            })
            .collect();
        assert_eq!(
            theme_weights,
            vec![
                ("Montserrat (Headings)", None, false),
                ("Inter (Body)", None, false),
            ]
        );
    }
}
