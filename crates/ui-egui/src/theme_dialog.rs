//! Design › Colours: the Theme colours window (the named colours and the course palette),
//! and Design › Fonts: the theme font pairs and the Create New Theme Fonts window.

use crate::EditorRequest;
use crate::dialog::{Action, Actions, Category, Dialog, Form};
use crate::font_picker::{FontPickerAction, show_font_picker};
use crate::properties::is_committed;
use coursecraft_course::{
    ALL_THEME_COLOR_SLOTS, Course, OPTIONAL_THEME_COLOR_SLOTS, Theme, ThemeColorSlot as Slot,
};

/// A category of the Theme colours window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ThemeCategory {
    #[default]
    Text,
    Accents,
    Links,
    /// The course's own colours, beside the theme's slots.
    Palette,
}

impl ThemeCategory {
    const ALL: [Self; 4] = [Self::Text, Self::Accents, Self::Links, Self::Palette];

    fn label(self) -> &'static str {
        match self {
            Self::Text => tl!("Text and background"),
            Self::Accents => tl!("Accents"),
            Self::Links => tl!("Links"),
            Self::Palette => tl!("Palette"),
        }
    }

    fn icon(self) -> coursecraft_render::Icon {
        use coursecraft_render::Icon;
        match self {
            Self::Text => Icon::TextT,
            Self::Accents => Icon::Drop,
            Self::Links => Icon::Link,
            Self::Palette => Icon::Palette,
        }
    }

    fn holds(self, slot: Slot) -> bool {
        match slot {
            Slot::Text | Slot::Background | Slot::Text2 | Slot::Background2 => self == Self::Text,
            Slot::Link | Slot::VisitedLink => self == Self::Links,
            _ => self == Self::Accents,
        }
    }
}

/// Local buffers for editing the Course Theme.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ThemeDialogState {
    pub last_synced_revision: crate::SyncRevision,
    pub(crate) slot_drafts: [String; ALL_THEME_COLOR_SLOTS.len()],
    slot_use_counts: [Option<usize>; ALL_THEME_COLOR_SLOTS.len()],
    keep_matching_uses: bool,
    /// The category on show.
    pub(crate) category: ThemeCategory,
    /// The Create New Theme Fonts dialog is open.
    pub fonts_open: bool,
    /// Heading and body font chosen in that dialog, not yet saved.
    pub fonts_heading: String,
    pub fonts_heading_weight: Option<u16>,
    pub fonts_body: String,
    pub fonts_body_weight: Option<u16>,
    /// "Reset to defaults" was clicked and waits for the person to confirm.
    pub confirm_reset: bool,
}

impl ThemeDialogState {
    /// True when the Create New Theme Fonts dialog has font picks different from `course`.
    #[must_use]
    pub(crate) fn has_unsaved_fonts(&self, course: &coursecraft_course::Course) -> bool {
        if !self.fonts_open {
            return false;
        }
        let cur_body = course.theme.font.trim();
        let cur_heading = course
            .theme
            .heading_font
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(cur_body);
        self.fonts_body.trim() != cur_body || self.fonts_heading.trim() != cur_heading
    }
}

/// The most course fonts the Design › Fonts ▾ built-in pairs draw on.
const MAX_PAIR_FONTS: usize = 4;

/// The built-in `(heading, body)` pairs Design › Fonts ▾ lists: Inter for both,
/// then each course font as heading over Inter and as body under Inter.
#[must_use]
pub fn builtin_font_pairs(course_fonts: &[&str]) -> Vec<(String, String)> {
    let mut pairs = vec![("Inter".to_owned(), "Inter".to_owned())];
    for font in course_fonts
        .iter()
        .filter(|f| {
            !f.eq_ignore_ascii_case("Inter") && !coursecraft_render::is_legacy_default_font(f)
        })
        .take(MAX_PAIR_FONTS)
    {
        for pair in [
            ((*font).to_owned(), "Inter".to_owned()),
            ("Inter".to_owned(), (*font).to_owned()),
        ] {
            if !pairs.contains(&pair) {
                pairs.push(pair);
            }
        }
    }
    pairs
}

/// The `theme.apply` parameters that set one heading and body pair in a
/// single command. A heading equal to the body clears `heading_font`.
#[must_use]
pub fn font_pair_params(heading: &str, body: &str) -> serde_json::Value {
    let heading = heading.trim();
    let body = body.trim();
    if heading.is_empty() || heading.eq_ignore_ascii_case(body) {
        serde_json::json!({ "font": body, "heading_font": serde_json::Value::Null })
    } else {
        serde_json::json!({ "font": body, "heading_font": heading })
    }
}

/// Open the Create New Theme Fonts dialog with the theme's current fonts.
pub fn open_theme_fonts_dialog(editor: &mut crate::Editor) {
    let theme = &editor.session.course.theme;
    editor.ui.theme_dialog.fonts_heading = theme.heading_font_or_body().to_owned();
    editor.ui.theme_dialog.fonts_heading_weight = theme.heading_font_weight;
    editor.ui.theme_dialog.fonts_body = theme.font.clone();
    editor.ui.theme_dialog.fonts_body_weight = theme.font_weight;
    editor.ui.theme_dialog.fonts_open = true;
}

/// Design › Fonts ▾: the built-in pairs and Create New Theme Fonts….
pub fn theme_fonts_menu(editor: &mut crate::Editor, ui: &mut egui::Ui) {
    let families: Vec<String> = editor
        .session
        .course
        .font_families()
        .into_iter()
        .map(str::to_owned)
        .collect();
    let refs: Vec<&str> = families.iter().map(String::as_str).collect();
    let theme = &editor.session.course.theme;
    let (cur_h, cur_b) = (theme.heading_font_or_body().to_owned(), theme.font.clone());
    let mut chosen: Option<(String, String)> = None;
    let mut hovered: Option<(String, String)> = None;
    for (h, b) in builtin_font_pairs(&refs) {
        let on = h.eq_ignore_ascii_case(&cur_h)
            && b.eq_ignore_ascii_case(&cur_b)
            && theme.heading_font_weight.is_none()
            && theme.font_weight.is_none();
        let label = format!("{h} / {b}");
        let resp = ui.add(egui::Button::selectable(on, label));
        if resp.hovered() {
            hovered = Some((h.clone(), b.clone()));
        }
        if resp.clicked() {
            chosen = Some((h, b));
        }
    }
    ui.separator();
    if ui.button(tl!("Create New Theme Fonts…")).clicked() {
        open_theme_fonts_dialog(editor);
        ui.close();
    }
    if let Some((h, b)) = chosen {
        let mut params = font_pair_params(&h, &b);
        params["font_weight"] = serde_json::Value::Null;
        params["heading_font_weight"] = serde_json::Value::Null;
        editor.apply_theme(params);
        ui.close();
    } else if let Some((heading, body)) = hovered {
        let rev = editor.session.revision;
        let slide_id = editor.selection.slide.clone();
        editor.ui.hover_preview.hover(
            ui.ctx(),
            crate::hover_preview::HoverTarget::ThemeFonts { heading, body },
            rev,
            &slide_id,
        );
    }
}

/// The Create New Theme Fonts dialog: heading and body pickers, a live sample,
/// and Save, which sets both fonts in one `theme.apply`.
pub fn show_theme_fonts_window(editor: &mut crate::Editor, ctx: &egui::Context) {
    if !editor.ui.theme_dialog.fonts_open {
        return;
    }
    editor.ui.properties_lists.ensure(
        editor.session.revision,
        &editor.session.course,
        &editor.media,
    );
    let mut open = true;
    let mut close = false;
    let mut save = false;
    Dialog::new(
        tl!("Create New Theme Fonts"),
        egui::Id::unique("theme_fonts_dialog"),
    )
    .open(&mut open)
    .width(crate::dialog::DIALOG_SMALL)
    .show_with_footer(ctx, |dialog| {
        dialog.body(|ui| {
            let form = Form::new(ui, &[tl!("Heading font"), tl!("Body font")]);
            for heading in [true, false] {
                let label = if heading {
                    tl!("Heading font")
                } else {
                    tl!("Body font")
                };
                let state = &mut editor.ui;
                let draft = &mut state.course.theme_dialog;
                let (current, current_weight) = if heading {
                    (&mut draft.fonts_heading, &mut draft.fonts_heading_weight)
                } else {
                    (&mut draft.fonts_body, &mut draft.fonts_body_weight)
                };
                let picked = form.row(ui, label, |ui, _| {
                    show_font_picker(
                        ui,
                        if heading {
                            "theme_fonts_heading"
                        } else {
                            "theme_fonts_body"
                        },
                        current,
                        *current_weight,
                        true,
                        &state.properties_lists.font_families,
                        &mut state.properties.recent_fonts,
                        state.system_fonts.as_deref(),
                        &mut state.properties.system_fonts_list_requested,
                        &mut state.properties.system_font_search,
                        &mut editor.pending_requests,
                    )
                });
                let choice = match picked {
                    Some(FontPickerAction::PickCourseOrRecent { family, weight }) => {
                        Some((family, weight))
                    }
                    Some(FontPickerAction::PickSystem { family, weight }) => {
                        let request = if let Some(weight) = weight {
                            EditorRequest::AddWeightedSystemFont {
                                family: family.clone(),
                                weight,
                                steps: Vec::new(),
                            }
                        } else {
                            EditorRequest::AddSystemFont {
                                family: family.clone(),
                                apply: None,
                            }
                        };
                        editor.pending_requests.push(request);
                        Some((family, weight))
                    }
                    Some(FontPickerAction::AddFont) => {
                        editor.pending_requests.push(EditorRequest::PickFonts);
                        None
                    }
                    None => None,
                };
                if let Some((family, weight)) = choice {
                    *current_weight = selected_weight(current, *current_weight, &family, weight);
                    *current = family;
                }
            }
            ui.add_space(crate::dialog::GROUP_GAP - crate::dialog::ROW_GAP);
            let p = coursecraft_render::palette(ui.ctx());
            let heading_font = coursecraft_render::slide_font_weighted(
                ui.ctx(),
                Some(&editor.ui.theme_dialog.fonts_heading),
                editor.ui.theme_dialog.fonts_heading_weight.unwrap_or(700),
                false,
                24.0,
            );
            let body_font = coursecraft_render::slide_font_weighted(
                ui.ctx(),
                Some(&editor.ui.theme_dialog.fonts_body),
                editor.ui.theme_dialog.fonts_body_weight.unwrap_or(400),
                false,
                15.0,
            );
            ui.label(
                egui::RichText::new(tl!("Heading"))
                    .font(heading_font)
                    .color(p.text),
            );
            ui.label(
                egui::RichText::new(tl!("Body text sample"))
                    .font(body_font)
                    .color(p.text),
            );
        });
        match dialog.actions(Actions::cancel_and(tl!("Save"))) {
            Some(Action::Primary) => save = true,
            Some(_) => close = true,
            None => {}
        }
    });
    if save {
        let mut params = font_pair_params(
            &editor.ui.theme_dialog.fonts_heading,
            &editor.ui.theme_dialog.fonts_body,
        );
        params["font_weight"] = serde_json::json!(editor.ui.theme_dialog.fonts_body_weight);
        params["heading_font_weight"] =
            serde_json::json!(editor.ui.theme_dialog.fonts_heading_weight);
        editor.apply_theme(params);
        close = true;
    }
    if close || !open {
        editor.ui.theme_dialog.fonts_open = false;
    }
}

impl ThemeDialogState {
    /// Resync state buffers from course data on revision change.
    pub fn sync(&mut self, course: &Course, revision: u64) {
        if self.last_synced_revision.is(revision) {
            return;
        }
        self.last_synced_revision.set(revision);
        self.slot_drafts = ALL_THEME_COLOR_SLOTS.map(|slot| {
            let color = course
                .theme
                .slot(slot)
                .cloned()
                .unwrap_or_else(|| course.theme.effective_slot(slot))
                .0;
            coursecraft_course::normalize_hex(&color).unwrap_or(color)
        });
        self.slot_use_counts.fill(None);
    }
}

fn selected_weight(
    current: &str,
    current_weight: Option<u16>,
    family: &str,
    weight: Option<u16>,
) -> Option<u16> {
    weight.or_else(|| current_weight.filter(|_| current.eq_ignore_ascii_case(family)))
}

/// Open the Theme colours window (Design › Colours, the status bar's theme name).
pub(crate) fn open_theme_colours(editor: &mut crate::Editor) {
    editor.ui.show_theme_window = true;
}

fn show_theme_body(
    editor: &mut crate::Editor,
    ui: &mut egui::Ui,
    palette_actions: &mut Vec<(&'static str, serde_json::Value)>,
) {
    if editor.ui.theme_dialog.category == ThemeCategory::Palette {
        palette_actions.extend(crate::text_styles_ui::show_palette_section(
            ui,
            &editor.session.course,
        ));
    } else {
        show_theme_slots(
            ui,
            &editor.session.course,
            &mut editor.ui.theme_dialog,
            palette_actions,
        );
    }
}

pub(crate) fn slot_label(slot: Slot) -> &'static str {
    match slot {
        Slot::Text => tl!("Text"),
        Slot::Background => tl!("Background"),
        Slot::Text2 => tl!("Secondary text"),
        Slot::Background2 => tl!("Secondary background"),
        Slot::Accent => tl!("Accent 1"),
        Slot::Accent2 => tl!("Accent 2"),
        Slot::Accent3 => tl!("Accent 3"),
        Slot::Accent4 => tl!("Accent 4"),
        Slot::Accent5 => tl!("Accent 5"),
        Slot::Accent6 => tl!("Accent 6"),
        Slot::Link => tl!("Link"),
        Slot::VisitedLink => tl!("Visited link"),
    }
}

fn show_theme_slots(
    ui: &mut egui::Ui,
    course: &Course,
    state: &mut ThemeDialogState,
    actions: &mut Vec<crate::text_styles_ui::Action>,
) {
    let mut recolor = !state.keep_matching_uses;
    crate::widgets::checkbox(
        ui,
        &mut recolor,
        tl!("Recolour matching uses across course"),
    );
    state.keep_matching_uses = !recolor;

    let labels: Vec<String> = ALL_THEME_COLOR_SLOTS
        .into_iter()
        .map(|slot| crate::i18n::translate_with("{label} (Auto)", &[("label", slot_label(slot))]))
        .collect();
    // One label column for every category, so the colours never move.
    let form = Form::new(ui, &labels.iter().map(String::as_str).collect::<Vec<_>>());

    for (index, slot) in ALL_THEME_COLOR_SLOTS.into_iter().enumerate() {
        if !state.category.holds(slot) {
            continue;
        }
        let label = slot_label(slot);
        let field_label = match slot {
            Slot::Text => tl!("Text colour"),
            Slot::Background => tl!("Slide background"),
            _ => label,
        };
        let stored = course.theme.slot(slot);
        let effective = course.theme.effective_slot(slot);
        ui.push_id(slot.key(), |ui| {
            let row_label = if stored.is_some() {
                field_label.to_owned()
            } else {
                crate::i18n::translate_with("{label} (Auto)", &[("label", label)])
            };
            let draft = &mut state.slot_drafts[index];
            let controls = ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = crate::dialog::ROW_GAP;
                form.row(ui, &row_label, |_, _| {});
                let picked = crate::properties::named_color_swatch_picker(
                    ui,
                    draft,
                    slot.key(),
                    18.0,
                    4,
                    &crate::i18n::translate_with("Pick a colour ({label})", &[("label", label)]),
                );
                if picked && let Some(color) = coursecraft_course::normalize_hex(draft) {
                    *draft = color;
                }
                let mut field = crate::widgets::text_field(
                    ui,
                    egui::TextEdit::singleline(draft)
                        .align(egui::Align2::LEFT_CENTER)
                        .id_salt("hex")
                        .desired_width(86.0)
                        .char_limit(9),
                );
                ui.ctx().accesskit_node_builder(field.id, |node| {
                    node.set_label(crate::i18n::translate_with(
                        "{label} (Hex colour)",
                        &[("label", label)],
                    ));
                });
                if slot_hex(draft).is_none() {
                    ui.painter().rect_stroke(
                        field.rect,
                        4.0,
                        egui::Stroke::new(1.5, coursecraft_render::palette(ui.ctx()).danger),
                        egui::StrokeKind::Outside,
                    );
                    field = field
                        .on_hover_text(tl!("Invalid hex colour (expected #RRGGBB or #RRGGBBAA)"));
                }
                let committed = is_committed(&field, ui);
                let eyedropper = ui
                    .add(egui::Button::new(coursecraft_render::icon(
                        coursecraft_render::Icon::Target,
                        16.0,
                    )))
                    .on_hover_text(tl!("Eyedropper"));
                ui.ctx().accesskit_node_builder(eyedropper.id, |node| {
                    node.set_label(crate::i18n::translate_with(
                        "Eyedropper ({label})",
                        &[("label", label)],
                    ));
                });
                if eyedropper.clicked() {
                    let id = crate::properties::color_picker_id(ui, slot.key());
                    crate::eyedropper::start_pick(
                        ui.ctx(),
                        crate::eyedropper::field_key(&id.value()),
                    );
                }
                let button = ui
                    .add_enabled(
                        !slot.is_required() && stored.is_some(),
                        egui::Button::new(tl!("Reset to automatic")),
                    )
                    .on_disabled_hover_text(if slot.is_required() {
                        tl!("This slot requires a colour")
                    } else {
                        tl!("This slot already uses its automatic colour")
                    });
                ui.ctx().accesskit_node_builder(button.id, |node| {
                    node.set_label(crate::i18n::translate_with(
                        "Reset to automatic ({label})",
                        &[("label", label)],
                    ));
                });
                (picked, committed, button.clicked())
            });
            let (picked, committed, reset) = controls.inner;
            let model = stored.unwrap_or(&effective);
            let model_hex = coursecraft_course::normalize_hex(&model.0);
            if reset {
                actions.push((
                    "theme.set_color_slot",
                    serde_json::json!({
                        "slot": slot.key(), "color": null, "recolor": false,
                    }),
                ));
            } else if let Some(color) = slot_hex(draft)
                && ((picked || committed) && Some(&color) != model_hex.as_ref()
                    || (picked && stored.is_none()))
            {
                actions.push((
                    "theme.set_color_slot",
                    serde_json::json!({
                        "slot": slot.key(), "color": color, "recolor": recolor,
                    }),
                ));
            }
            if let Some(old) = stored {
                let count = &mut state.slot_use_counts[index];
                if count.is_none() && ui.is_rect_visible(controls.response.rect) {
                    *count = coursecraft_course::count_color_uses(course, &old.0).ok();
                }
                let uses = if recolor {
                    count.unwrap_or_default()
                } else {
                    0
                };
                let row = controls.response.rect;
                let place = if crate::i18n::is_rtl() {
                    egui::Rect::from_min_max(
                        egui::pos2(ui.max_rect().left(), row.top()),
                        egui::pos2(
                            (row.left() - crate::dialog::ROW_GAP).max(ui.max_rect().left()),
                            row.bottom(),
                        ),
                    )
                } else {
                    egui::Rect::from_min_max(
                        egui::pos2(
                            (row.right() + crate::dialog::ROW_GAP).min(ui.max_rect().right()),
                            row.top(),
                        ),
                        egui::pos2(ui.max_rect().right(), row.bottom()),
                    )
                };
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(place)
                        .layout(crate::i18n::row_layout()),
                    |ui| ui.small(crate::i18n::trn_count(uses, "{n} use", "{n} uses")),
                );
                if recolor && slot_color_is_shared(&course.theme, slot, &old.0) {
                    ui.small(tl!(
                        "Shared with another colour; only course objects change"
                    ));
                }
            }
        });
    }
}

fn slot_hex(draft: &str) -> Option<String> {
    matches!(draft.trim().len(), 7 | 9)
        .then(|| coursecraft_course::normalize_hex(draft))
        .flatten()
}

/// Buffered theme colours (the slot hex fields) that were typed but not yet committed, collected against the
/// pre-flush course snapshot so switching tabs or selection does not
/// discard them. A draft still equal to the slot's stored (or automatic)
/// colour makes no command.
pub(crate) fn collect_pending_edits(
    editor: &crate::Editor,
    expected_rev: u64,
) -> Vec<(&'static str, serde_json::Value)> {
    let state = &editor.ui.theme_dialog;
    if !state.last_synced_revision.is(expected_rev) {
        return Vec::new();
    }
    let course = &editor.session.course;
    let mut actions: Vec<(&'static str, serde_json::Value)> = Vec::new();
    let recolor = !state.keep_matching_uses;
    for (index, slot) in ALL_THEME_COLOR_SLOTS.into_iter().enumerate() {
        let Some(color) = slot_hex(&state.slot_drafts[index]) else {
            continue;
        };
        let model = course
            .theme
            .slot(slot)
            .cloned()
            .unwrap_or_else(|| course.theme.effective_slot(slot));
        let model_hex = coursecraft_course::normalize_hex(&model.0);
        if Some(&color) != model_hex.as_ref() {
            actions.push((
                "theme.set_color_slot",
                serde_json::json!({
                    "slot": slot.key(), "color": color, "recolor": recolor,
                }),
            ));
        }
    }

    actions
}

fn slot_color_is_shared(theme: &Theme, slot: Slot, old: &str) -> bool {
    ALL_THEME_COLOR_SLOTS
        .into_iter()
        .filter(|other| *other != slot)
        .filter_map(|other| theme.slot(other))
        .chain(theme.palette.iter().map(|entry| &entry.color))
        .any(|color| coursecraft_course::same_rgb(&color.0, old))
}

/// Render the Theme modal window dialog.
pub fn show_theme_dialog_window(editor: &mut crate::Editor, ctx: &egui::Context) {
    if !editor.ui.show_theme_window {
        editor.ui.theme_dialog.confirm_reset = false;
    }
    show_theme_fonts_window(editor, ctx);
    if !editor.ui.show_theme_window {
        return;
    }

    editor
        .ui
        .theme_dialog
        .sync(&editor.session.course, editor.session.revision);
    editor.ui.properties_lists.ensure(
        editor.session.revision,
        &editor.session.course,
        &editor.media,
    );

    let mut open = true;
    let mut close = false;
    let mut update_theme: Option<serde_json::Value> = None;
    let mut palette_actions = Vec::new();

    let has_confirm = editor.ui.theme_dialog.confirm_reset;
    // The id stays English, so a changed language keeps the window where it was.
    Dialog::new(tl!("Theme colours"), egui::Id::unique("theme_dialog"))
        .open(&mut open)
        .close_on_escape(!has_confirm)
        .width(crate::dialog::DIALOG_LARGE)
        .height(crate::dialog::DIALOG_LARGE_HEIGHT)
        .show_with_footer(ctx, |dialog| {
            let categories = ThemeCategory::ALL.map(|c| Category::new(c, c.icon(), c.label()));
            let mut category = editor.ui.theme_dialog.category;
            dialog.categories(&mut category, &categories, |dialog, category| {
                if editor.ui.theme_dialog.category != category {
                    // A colour typed and not entered is kept, not dropped.
                    editor.flush_panel_edits();
                    editor.ui.theme_dialog.category = category;
                }
                dialog.body(|ui| show_theme_body(editor, ui, &mut palette_actions));
            });
            let (reset, closed) = dialog.actions_with(Actions::close(), |ui| {
                ui.button(tl!("Reset to defaults…")).clicked()
            });
            if reset {
                editor.ui.theme_dialog.confirm_reset = true;
            }
            close = closed.is_some();
        });

    if editor.ui.theme_dialog.confirm_reset
        && !close
        && open
        && show_reset_confirm(&mut editor.ui.theme_dialog, ctx)
    {
        update_theme = Some(default_theme_params());
    }

    if let Some(params) = update_theme {
        editor.run("course.set_theme", params);
    }

    for (id, params) in palette_actions {
        editor.run(id, params);
    }

    if close || !open {
        editor.ui.show_theme_window = false;
        editor.ui.theme_dialog.confirm_reset = false;
        // Draft edits that were never applied must not come back on the next open (`N103`).
        editor.ui.theme_dialog.last_synced_revision = crate::SyncRevision::default();
    }
}

/// Ask before "Reset to defaults" replaces every theme color and font.
/// Returns `true` when the person confirms. Any answer clears the request.
fn show_reset_confirm(state: &mut ThemeDialogState, ctx: &egui::Context) -> bool {
    let answer = crate::dialog::confirm(
        ctx,
        egui::Id::unique("theme_reset_confirm"),
        tl!("Reset theme"),
        tl!("Reset the theme colours, fonts and player bar to the defaults?"),
        Actions::new()
            .cancel(tl!("Cancel"))
            .danger(tl!("Reset theme")),
    );
    if answer.is_some() {
        state.confirm_reset = false;
    }
    answer == Some(Action::Primary)
}

/// The `course.set_theme` parameters that apply the default theme.
fn default_theme_params() -> serde_json::Value {
    let def = Theme::default();
    let mut params = serde_json::json!({
        "accent": def.accent.0,
        "background": def.background.0,
        "text": def.text.0,
        "font": def.font,
        "heading_font": serde_json::Value::Null,
        "font_weight": serde_json::Value::Null,
        "heading_font_weight": serde_json::Value::Null,
        "bar": def.player.bar.0,
        "bar_text": def.player.bar_text.0,
        "player_mode": def.player.mode,
        "player_colors": def.player.colors,
        "player_ground": serde_json::Value::Null,
        "player_panel": serde_json::Value::Null,
        "player_panel_text": serde_json::Value::Null,
        "player_accent": serde_json::Value::Null,
        "player_radius": serde_json::Value::Null,
        "player_font": serde_json::Value::Null,
        "player_theme_font": false,
    });
    for slot in OPTIONAL_THEME_COLOR_SLOTS {
        params[slot.key()] = serde_json::Value::Null;
    }
    params
}
