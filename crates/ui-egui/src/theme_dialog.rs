//! Theme window dialog: accent, background, text color, player bar colors, font name.

use crate::EditorRequest;
use crate::dialog::Dialog;
use crate::font_picker::{FontPickerAction, show_font_picker};
use crate::properties::{is_committed, show_color_field};
use coursecraft_course::{
    ALL_THEME_COLOR_SLOTS, ChromeMode, Course, LIGHT_BAR_COLOR, LIGHT_BAR_TEXT_COLOR,
    OPTIONAL_THEME_COLOR_SLOTS, Theme, ThemeColorSlot as Slot,
};

/// Local buffers for editing the Course Theme.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ThemeDialogState {
    pub last_synced_revision: crate::SyncRevision,
    pub accent: String,
    slot_drafts: [String; ALL_THEME_COLOR_SLOTS.len()],
    slot_use_counts: [Option<usize>; ALL_THEME_COLOR_SLOTS.len()],
    keep_matching_uses: bool,
    pub(crate) scroll_to_palette: bool,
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
    Dialog::new(tl!("Create New Theme Fonts"))
        .id(egui::Id::unique("theme_fonts_dialog"))
        .open(&mut open)
        .width(420.0)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                for heading in [true, false] {
                    let label = if heading { "Heading font" } else { "Body font" };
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
        self.accent = course.theme.accent.0.clone();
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

/// What the Theme rows asked for this frame; [`finish_theme_section`] runs it.
#[derive(Default)]
pub(crate) struct ThemeEdits {
    update_theme: Option<serde_json::Value>,
    palette_actions: Vec<crate::text_styles_ui::Action>,
    open_fonts: bool,
}

/// Properties › Course › Theme. Common rows: the body font and Theme fonts….
/// More… rows: the named colour slots, the free palette and Reset to defaults.
pub(crate) fn show_theme_section(
    editor: &mut crate::Editor,
    ui: &mut egui::Ui,
    rows: crate::properties::SectionRows,
    edits: &mut ThemeEdits,
) {
    editor
        .ui
        .theme_dialog
        .sync(&editor.session.course, editor.session.revision);
    editor.ui.properties_lists.ensure(
        editor.session.revision,
        &editor.session.course,
        &editor.media,
    );
    match rows {
        crate::properties::SectionRows::Common => {
            show_theme_typography(editor, ui, &mut edits.update_theme);
            if ui.button(tl!("Theme fonts…")).clicked() {
                edits.open_fonts = true;
            }
        }
        crate::properties::SectionRows::More => {
            ui.add_space(4.0);
            show_theme_slots(
                ui,
                &editor.session.course,
                &mut editor.ui.theme_dialog,
                &mut edits.palette_actions,
            );
            ui.add_space(8.0);
            ui.separator();
            edits
                .palette_actions
                .extend(crate::text_styles_ui::show_palette_section(
                    ui,
                    &editor.session.course,
                ));
            ui.add_space(8.0);
            if ui.button(tl!("Reset to defaults")).clicked() {
                editor.ui.theme_dialog.confirm_reset = true;
            }
        }
    }
}

/// Run what the Theme rows asked for, after asking about a pending Reset to defaults.
pub(crate) fn finish_theme_section(
    editor: &mut crate::Editor,
    ctx: &egui::Context,
    edits: ThemeEdits,
) {
    let mut update_theme = edits.update_theme;
    if editor.ui.theme_dialog.confirm_reset && show_reset_confirm(&mut editor.ui.theme_dialog, ctx)
    {
        update_theme = Some(reset_theme_to_defaults(&mut editor.ui.theme_dialog));
    }
    if edits.open_fonts {
        open_theme_fonts_dialog(editor);
    }
    if let Some(params) = update_theme {
        editor.run("course.set_theme", params);
    }
    for (id, params) in edits.palette_actions {
        editor.run(id, params);
    }
}

fn show_theme_body(
    editor: &mut crate::Editor,
    ui: &mut egui::Ui,
    update_theme: &mut Option<serde_json::Value>,
    palette_actions: &mut Vec<(&'static str, serde_json::Value)>,
) {
    ui.heading(tl!("Colours"));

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
                    crate::tc!("theme", "Light"),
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
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
        let accent = editor.session.course.theme.effective_slot(Slot::Accent);
        if let Some(color) = coursecraft_render::parse_color(&accent) {
            ui.painter().rect_filled(rect, 4.0, color);
        }
        ui.label(tl!("Accent"))
            .on_hover_text(tl!("The player uses Accent 1 from the theme"));
    });

    ui.add_space(8.0);
    ui.separator();
    ui.heading(tl!("Typography"));
    show_theme_typography(editor, ui, update_theme);

    ui.add_space(8.0);
    ui.separator();
    show_theme_slots(
        ui,
        &editor.session.course,
        &mut editor.ui.theme_dialog,
        palette_actions,
    );
    ui.add_space(8.0);
    ui.separator();
    let palette_top = ui.cursor().min;
    palette_actions.extend(crate::text_styles_ui::show_palette_section(
        ui,
        &editor.session.course,
    ));
    if editor.ui.theme_dialog.scroll_to_palette && !ui.is_sizing_pass() {
        let heading = egui::Rect::from_min_size(palette_top, egui::vec2(1.0, 28.0));
        if ui.clip_rect().contains_rect(heading) {
            editor.ui.theme_dialog.scroll_to_palette = false;
        } else {
            ui.scroll_to_rect_animation(
                heading,
                Some(egui::Align::TOP),
                egui::style::ScrollAnimation::none(),
            );
        }
    }
}

fn show_theme_typography(
    editor: &mut crate::Editor,
    ui: &mut egui::Ui,
    update_theme: &mut Option<serde_json::Value>,
) {
    let state = &mut editor.ui;
    let picked = crate::properties::inspector_row(ui, "Font name", |ui| {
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
    ui.checkbox(&mut recolor, tl!("Recolour matching uses across course"));
    state.keep_matching_uses = !recolor;

    for (index, slot) in ALL_THEME_COLOR_SLOTS.into_iter().enumerate() {
        match slot {
            Slot::Text => {
                ui.heading(tl!("Text and background"));
            }
            Slot::Accent => {
                ui.heading(tl!("Accents"));
            }
            Slot::Link => {
                ui.heading(tl!("Links"));
            }
            _ => {}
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
            if stored.is_some() {
                ui.label(field_label);
            } else {
                ui.label(crate::i18n::translate_with(
                    "{label} (Auto)",
                    &[("label", label)],
                ));
            }
            let draft = &mut state.slot_drafts[index];
            let controls = ui.horizontal_wrapped(|ui| {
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
                let mut field = ui.add(
                    egui::TextEdit::singleline(draft)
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
                let eyedropper = ui.add(egui::Button::new(coursecraft_render::icon_text(
                    coursecraft_render::Icon::Target,
                    tl!("Eyedropper"),
                )));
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
                ui.small(crate::i18n::translate_with(
                    "{count} uses",
                    &[(
                        "count",
                        &crate::i18n::format_integer(if recolor {
                            count.unwrap_or_default()
                        } else {
                            0
                        }),
                    )],
                ));
                if recolor && slot_color_is_shared(&course.theme, slot, &old.0) {
                    ui.small(tl!(
                        "Shared with another colour; only course objects change"
                    ));
                }
            }
            ui.add_space(4.0);
        });
    }
}

fn slot_hex(draft: &str) -> Option<String> {
    matches!(draft.trim().len(), 7 | 9)
        .then(|| coursecraft_course::normalize_hex(draft))
        .flatten()
}

/// Buffered theme colours (the slot hex fields and the player bar/accent
/// fields) that were typed but not yet committed, collected against the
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

    let mut patch = serde_json::Map::new();
    for (key, draft, saved) in [
        (
            "bar",
            state.bar.as_str(),
            course.theme.player.bar.0.as_str(),
        ),
        (
            "bar_text",
            state.bar_text.as_str(),
            course.theme.player.bar_text.0.as_str(),
        ),
        (
            "accent",
            state.accent.as_str(),
            course.theme.accent.0.as_str(),
        ),
    ] {
        let trimmed = draft.trim();
        if trimmed != saved && coursecraft_course::normalize_hex(trimmed).is_some() {
            patch.insert(key.to_owned(), serde_json::json!(trimmed));
        }
    }
    if !patch.is_empty() {
        actions.push(("course.set_theme", serde_json::Value::Object(patch)));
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
    if !editor.ui.show_theme_window && !crate::properties::course_tab_shown(editor) {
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
        .pinned_top()
        .show_with_footer(ctx, |dialog| {
            dialog.ui().horizontal(|ui| {
                if ui.button(tl!("Theme fonts…")).clicked() {
                    open_fonts = true;
                }
                if ui.button(tl!("Go to palette")).clicked() {
                    editor.ui.theme_dialog.scroll_to_palette = true;
                }
            });
            dialog.body(|ui| {
                show_theme_body(editor, ui, &mut update_theme, &mut palette_actions);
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
        editor.ui.theme_dialog.scroll_to_palette = false;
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
    state.font = def.font.clone();
    state.font_weight = def.font_weight;
    state.bar = def.player.bar.0.clone();
    state.bar_text = def.player.bar_text.0.clone();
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
    });
    for slot in OPTIONAL_THEME_COLOR_SLOTS {
        params[slot.key()] = serde_json::Value::Null;
    }
    params
}
