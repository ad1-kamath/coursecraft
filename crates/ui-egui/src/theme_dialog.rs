//! Theme window dialog: accent, background, text color, player bar colors, font name.

use crate::EditorRequest;
use crate::dialog::Dialog;
use crate::font_picker::{FontPickerAction, show_font_picker};
use crate::properties::{is_committed, show_color_field};
use coursecraft_course::{ChromeMode, Course, LIGHT_BAR_COLOR, LIGHT_BAR_TEXT_COLOR, Theme};

/// Local buffers for editing the Course Theme.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ThemeDialogState {
    pub last_synced_revision: crate::SyncRevision,
    pub accent: String,
    pub background: String,
    pub text: String,
    pub font: String,
    pub font_weight: Option<u16>,
    pub bar: String,
    pub bar_text: String,
    /// The Create New Theme Fonts dialog is open.
    pub fonts_open: bool,
    /// The Theme window opened that dialog, so closing the Theme window closes it too.
    pub fonts_from_theme_window: bool,
    /// Heading and body font chosen in that dialog, not yet saved.
    pub fonts_heading: String,
    pub fonts_heading_weight: Option<u16>,
    pub fonts_body: String,
    pub fonts_body_weight: Option<u16>,
    /// "Reset to defaults" was clicked and waits for the person to confirm.
    pub confirm_reset: bool,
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

/// The `course.set_theme` parameters that set one heading and body pair in a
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
    editor.ui.theme_dialog.fonts_from_theme_window = false;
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
        editor.ui.hover_preview.clear();
        let mut params = font_pair_params(&h, &b);
        params["font_weight"] = serde_json::Value::Null;
        params["heading_font_weight"] = serde_json::Value::Null;
        editor.run("course.set_theme", params);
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
/// and Save, which sets both fonts in one `course.set_theme`.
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
    Dialog::new(tl!("Create New Theme Fonts"))
        .id(egui::Id::unique("theme_fonts_dialog"))
        .open(&mut open)
        .width(420.0)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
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
                    let picked = crate::properties::inspector_row(ui, label, |ui| {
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
                        *current_weight =
                            selected_weight(current, *current_weight, &family, weight);
                        *current = family;
                    }
                }
                ui.add_space(8.0);
                ui.separator();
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
            dialog.footer(|ui| {
                ui.horizontal(|ui| {
                    if crate::primary_button(ui, tl!("Save")).clicked() {
                        save = true;
                    }
                    if ui.button(tl!("Cancel")).clicked() {
                        close = true;
                    }
                });
            });
        });
    if save {
        let mut params = font_pair_params(
            &editor.ui.theme_dialog.fonts_heading,
            &editor.ui.theme_dialog.fonts_body,
        );
        params["font_weight"] = serde_json::json!(editor.ui.theme_dialog.fonts_body_weight);
        params["heading_font_weight"] =
            serde_json::json!(editor.ui.theme_dialog.fonts_heading_weight);
        editor.run("course.set_theme", params);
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
        self.accent = course.theme.accent.0.clone();
        self.background = course.theme.background.0.clone();
        self.text = course.theme.text.0.clone();
        self.font = course.theme.font.clone();
        self.font_weight = course.theme.font_weight;
        self.bar = course.theme.player.bar.0.clone();
        self.bar_text = course.theme.player.bar_text.0.clone();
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

fn body_font_params(
    state: &ThemeDialogState,
    family: &str,
    weight: Option<u16>,
) -> serde_json::Value {
    let mut params = serde_json::json!({ "font": family });
    let weight = selected_weight(&state.font, state.font_weight, family, weight);
    if weight != state.font_weight {
        params["font_weight"] = serde_json::json!(weight);
    }
    params
}

/// Render the dockable Theme settings panel (`Panel::Theme`).
pub(crate) fn show_theme_panel(editor: &mut crate::Editor, ui: &mut egui::Ui) {
    editor
        .ui
        .theme_dialog
        .sync(&editor.session.course, editor.session.revision);
    editor.ui.properties_lists.ensure(
        editor.session.revision,
        &editor.session.course,
        &editor.media,
    );

    let mut update_theme: Option<serde_json::Value> = None;
    let mut palette_actions = Vec::new();
    let mut open_fonts = false;

    let avail_w = ui.available_width();
    let inner_w = (avail_w - 2.0 * coursecraft_render::PANEL_MARGIN).max(40.0);
    egui::ScrollArea::vertical()
        .id_salt("theme_panel_scroll")
        .max_width(avail_w)
        .max_height(ui.available_height())
        .animated(false)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(coursecraft_render::PANEL_MARGIN);
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(
                    coursecraft_render::PANEL_MARGIN as i8,
                    0,
                ))
                .show(ui, |ui| {
                    ui.set_max_width(inner_w);
                    ui.spacing_mut().text_edit_width = ui
                        .spacing()
                        .text_edit_width
                        .min((inner_w - crate::properties::LABEL_COL_WIDTH - 16.0).max(40.0));
                    show_theme_body(
                        editor,
                        ui,
                        true,
                        &mut update_theme,
                        &mut palette_actions,
                        &mut open_fonts,
                    );
                    ui.add_space(8.0);
                    ui.separator();
                    if ui.button(tl!("Reset to defaults")).clicked() {
                        editor.ui.theme_dialog.confirm_reset = true;
                    }
                });
            ui.add_space(coursecraft_render::PANEL_MARGIN);
        });

    if editor.ui.theme_dialog.confirm_reset
        && show_reset_confirm(&mut editor.ui.theme_dialog, ui.ctx())
    {
        update_theme = Some(reset_theme_to_defaults(&mut editor.ui.theme_dialog));
    }
    if open_fonts {
        open_theme_fonts_dialog(editor);
    }
    if let Some(params) = update_theme {
        editor.run("course.set_theme", params);
    }
    for (id, params) in palette_actions {
        editor.run(id, params);
    }
}

fn show_theme_body(
    editor: &mut crate::Editor,
    ui: &mut egui::Ui,
    as_panel: bool,
    update_theme: &mut Option<serde_json::Value>,
    palette_actions: &mut Vec<(&'static str, serde_json::Value)>,
    open_fonts: &mut bool,
) {
    if as_panel {
        let mut state = std::mem::take(&mut editor.ui.panels);
        crate::panels::section_header(&mut state, ui, crate::panels::Section::ThemeColors);
        editor.ui.panels = state;
    } else {
        ui.heading(tl!("Colours"));
    }

    let (cr_acc, valid_acc) = show_color_field(
        ui,
        "Accent",
        &mut editor.ui.theme_dialog.accent,
        "theme_accent",
    );
    if is_committed(&cr_acc, ui)
        && valid_acc
        && editor.ui.theme_dialog.accent.trim() != editor.session.course.theme.accent.0
    {
        *update_theme = Some(serde_json::json!({
            "accent": editor.ui.theme_dialog.accent.trim(),
        }));
    }

    let (cr_bg, valid_bg) = show_color_field(
        ui,
        "Slide background",
        &mut editor.ui.theme_dialog.background,
        "theme_bg",
    );
    if is_committed(&cr_bg, ui)
        && valid_bg
        && editor.ui.theme_dialog.background.trim() != editor.session.course.theme.background.0
    {
        *update_theme = Some(serde_json::json!({
            "background": editor.ui.theme_dialog.background.trim(),
        }));
    }

    let (cr_txt, valid_txt) = show_color_field(
        ui,
        "Text colour",
        &mut editor.ui.theme_dialog.text,
        "theme_text",
    );
    if is_committed(&cr_txt, ui)
        && valid_txt
        && editor.ui.theme_dialog.text.trim() != editor.session.course.theme.text.0
    {
        *update_theme = Some(serde_json::json!({
            "text": editor.ui.theme_dialog.text.trim(),
        }));
    }

    ui.add_space(8.0);
    ui.separator();
    ui.heading(tl!("Player chrome"));

    // Presets set the mode (ground, menu, end card) and a matching
    // bar; the bar colours stay free to change afterwards.
    let mode = editor.session.course.theme.player.mode;
    crate::properties::inspector_row(ui, "Preset", |ui| {
        ui.horizontal(|ui| {
            for (preset, label, bar, bar_text) in [
                (
                    ChromeMode::Dark,
                    tl!("Dark"),
                    coursecraft_course::default_bar_color().0,
                    coursecraft_course::default_bar_text_color().0,
                ),
                (
                    ChromeMode::Light,
                    tl!("Light"),
                    LIGHT_BAR_COLOR.to_owned(),
                    LIGHT_BAR_TEXT_COLOR.to_owned(),
                ),
            ] {
                if ui.selectable_label(mode == preset, label).clicked() {
                    editor.ui.theme_dialog.bar = bar.clone();
                    editor.ui.theme_dialog.bar_text = bar_text.clone();
                    *update_theme = Some(serde_json::json!({
                        "player_mode": preset,
                        "bar": bar,
                        "bar_text": bar_text,
                    }));
                }
            }
        });
    });

    let (cr_bar, valid_bar) =
        show_color_field(ui, "Bar fill", &mut editor.ui.theme_dialog.bar, "theme_bar");
    if is_committed(&cr_bar, ui)
        && valid_bar
        && editor.ui.theme_dialog.bar.trim() != editor.session.course.theme.player.bar.0
    {
        *update_theme = Some(serde_json::json!({
            "bar": editor.ui.theme_dialog.bar.trim(),
        }));
    }

    let (cr_bar_txt, valid_bar_txt) = show_color_field(
        ui,
        "Bar text",
        &mut editor.ui.theme_dialog.bar_text,
        "theme_bar_text",
    );
    if is_committed(&cr_bar_txt, ui)
        && valid_bar_txt
        && editor.ui.theme_dialog.bar_text.trim() != editor.session.course.theme.player.bar_text.0
    {
        *update_theme = Some(serde_json::json!({
            "bar_text": editor.ui.theme_dialog.bar_text.trim(),
        }));
    }

    ui.add_space(8.0);
    ui.separator();
    *palette_actions = crate::text_styles_ui::show_palette_section(ui, &editor.session.course);

    ui.add_space(8.0);
    ui.separator();
    if as_panel {
        let mut state = std::mem::take(&mut editor.ui.panels);
        crate::panels::section_header(&mut state, ui, crate::panels::Section::ThemeFonts);
        editor.ui.panels = state;
    } else {
        ui.heading(tl!("Typography"));
    }

    let state = &mut editor.ui;
    let picked = crate::properties::inspector_row(ui, tl!("Font name"), |ui| {
        show_font_picker(
            ui,
            "theme_font",
            &state.course.theme_dialog.font,
            state.theme_dialog.font_weight,
            true,
            &state.properties_lists.font_families,
            &mut state.properties.recent_fonts,
            state.system_fonts.as_deref(),
            &mut state.properties.system_fonts_list_requested,
            &mut state.properties.system_font_search,
            &mut editor.pending_requests,
        )
    });
    if ui.button(tl!("Theme fonts…")).clicked() {
        *open_fonts = true;
    }
    match picked {
        Some(FontPickerAction::PickCourseOrRecent {
            family: name,
            weight,
        }) if state.theme_dialog.font != name
            || weight.is_some_and(|w| Some(w) != state.theme_dialog.font_weight) =>
        {
            *update_theme = Some(body_font_params(&state.theme_dialog, &name, weight));
            state.theme_dialog.font_weight = selected_weight(
                &state.theme_dialog.font,
                state.theme_dialog.font_weight,
                &name,
                weight,
            );
            state.theme_dialog.font = name;
        }
        Some(FontPickerAction::PickSystem {
            family: name,
            weight,
        }) => {
            // The host applies the command only after embedding succeeds.
            // The dialog then picks up the new font on revision sync.
            let step = (
                "course.set_theme".to_owned(),
                body_font_params(&state.theme_dialog, &name, weight),
            );
            let request = if let Some(weight) = weight {
                EditorRequest::AddWeightedSystemFont {
                    family: name,
                    weight,
                    steps: vec![step],
                }
            } else {
                EditorRequest::AddSystemFont {
                    family: name,
                    apply: Some(step),
                }
            };
            editor.pending_requests.push(request);
        }
        Some(FontPickerAction::AddFont) => {
            editor.pending_requests.push(EditorRequest::PickFonts);
        }
        Some(FontPickerAction::PickCourseOrRecent { .. }) | None => {}
    }
}

/// Render the Theme modal window dialog.
pub fn show_theme_dialog_window(editor: &mut crate::Editor, ctx: &egui::Context) {
    let theme_panel_visible = if editor.ui.dock.enabled {
        editor.ui.dock.rect(crate::dock::Panel::Theme).is_some()
    } else {
        editor
            .ui
            .panels
            .floating
            .contains(&crate::dock::Panel::Theme)
    };
    if !editor.ui.show_theme_window && !theme_panel_visible {
        editor.ui.theme_dialog.confirm_reset = false;
    }
    if editor.ui.theme_dialog.fonts_from_theme_window && !editor.ui.show_theme_window {
        // A child window never outlives the Theme window that opened it.
        editor.ui.theme_dialog.fonts_open = false;
        editor.ui.theme_dialog.fonts_from_theme_window = false;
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
    let mut open_fonts = false;

    let has_confirm = editor.ui.theme_dialog.confirm_reset;
    // The id stays English, so a changed language keeps the window where it was.
    Dialog::new(tl!("Theme"))
        .id(egui::Id::unique("theme_dialog"))
        .open(&mut open)
        .close_on_escape(!has_confirm)
        .width(420.0)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                show_theme_body(
                    editor,
                    ui,
                    false,
                    &mut update_theme,
                    &mut palette_actions,
                    &mut open_fonts,
                );
            });
            dialog.footer(|ui| {
                ui.horizontal(|ui| {
                    if ui.button(tl!("Reset to defaults")).clicked() {
                        editor.ui.theme_dialog.confirm_reset = true;
                    }

                    if crate::primary_button(ui, tl!("Close")).clicked() {
                        close = true;
                    }
                });
            });
        });

    if editor.ui.theme_dialog.confirm_reset
        && !close
        && open
        && show_reset_confirm(&mut editor.ui.theme_dialog, ctx)
    {
        update_theme = Some(reset_theme_to_defaults(&mut editor.ui.theme_dialog));
    }

    if open_fonts {
        open_theme_fonts_dialog(editor);
        editor.ui.theme_dialog.fonts_from_theme_window = true;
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
    let mut open = true;
    let mut confirmed = false;
    let mut cancel = false;
    Dialog::new(tl!("Reset theme"))
        .id(egui::Id::unique("theme_reset_confirm"))
        .open(&mut open)
        .width(340.0)
        .show(ctx, |ui| {
            ui.label(tl!(
                "Reset the theme colors, font and player bar to the defaults?"
            ));
            ui.horizontal(|ui| {
                if ui.button(tl!("Reset")).clicked() {
                    confirmed = true;
                }
                if ui.button(tl!("Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
    if confirmed || cancel || !open {
        state.confirm_reset = false;
    }
    confirmed
}

/// Put the default theme in the dialog buffers and return the
/// `course.set_theme` parameters that apply it.
fn reset_theme_to_defaults(state: &mut ThemeDialogState) -> serde_json::Value {
    let def = Theme::default();
    state.accent = def.accent.0.clone();
    state.background = def.background.0.clone();
    state.text = def.text.0.clone();
    state.font = def.font.clone();
    state.font_weight = def.font_weight;
    state.bar = def.player.bar.0.clone();
    state.bar_text = def.player.bar_text.0.clone();
    serde_json::json!({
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
    })
}
