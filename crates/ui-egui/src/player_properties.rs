//! Player Properties dialog: 7-tab player configuration with a live preview of
//! the player chrome.
//!
//! Reuses shared helpers and engine commands from [`crate::course_settings`]
//! and [`crate::resources_ui`] so Course Settings and Player Properties stay
//! consistent and every edit goes through `coursecraft-engine`.

use crate::course_settings::{
    ImageChoice, apply_string_updates, bool_variable_names, course_player_params,
    export_player_preset, image_picker, layout_picker, nav_mode_label, next_rule_editor,
    run_caption_patch, seekbar_hint, seekbar_label, show_caption_style_rows, show_labels_tab,
    slide_override_note,
};
use crate::dialog::{Dialog, Form};
use crate::properties::{is_committed, show_color_field};
use coursecraft_course::{
    CaptionPosition, ChromeMode, Course, LIGHT_BAR_COLOR, LIGHT_BAR_TEXT_COLOR, NavMode,
    PlayerLayout, PlayerOverrideField, SeekbarBehaviour,
};
use coursecraft_render::ChromePalette;
use egui::{CornerRadius, Stroke, StrokeKind};

fn bar_off_tooltip() -> &'static str {
    crate::tl!("Turn the player bar on to use this")
}

/// Tabs in the Player Properties dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayerPropertiesTab {
    #[default]
    Features,
    Menu,
    Resources,
    Glossary,
    ColoursAndEffects,
    TextLabels,
    Other,
}

impl PlayerPropertiesTab {
    /// Every tab, in the order shown in the dialog's top tab strip.
    pub const ALL: [Self; 7] = [
        Self::Features,
        Self::Menu,
        Self::Resources,
        Self::Glossary,
        Self::ColoursAndEffects,
        Self::TextLabels,
        Self::Other,
    ];

    /// Localized label for the tab strip.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Features => crate::tl!("Features"),
            Self::Menu => crate::tl!("Menu"),
            Self::Resources => crate::tl!("Resources"),
            Self::Glossary => crate::tl!("Glossary"),
            Self::ColoursAndEffects => crate::tl!("Colours and effects"),
            Self::TextLabels => crate::tl!("Text labels"),
            Self::Other => crate::tl!("Other"),
        }
    }
}

/// Which drawer tab the live preview is currently inspecting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewDrawerTab {
    #[default]
    Menu,
    Resources,
    Glossary,
    Notes,
}

impl PreviewDrawerTab {
    const ALL: [Self; 4] = [Self::Menu, Self::Resources, Self::Glossary, Self::Notes];

    fn label(self, course: &Course) -> String {
        let (key, fallback) = match self {
            Self::Menu => ("tabMenu", crate::tl!("Menu")),
            Self::Resources => ("tabResources", crate::tl!("Resources")),
            Self::Glossary => ("tabGlossary", crate::tl!("Glossary")),
            Self::Notes => ("tabTranscript", crate::tl!("Transcript")),
        };
        let s = course.chrome_string(key);
        if s.trim().is_empty() {
            fallback.to_owned()
        } else {
            s.to_owned()
        }
    }
}

/// Persistent UI state for the Player Properties dialog.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlayerPropertiesState {
    pub open: bool,
    pub tab: PlayerPropertiesTab,
    pub preview_drawer: PreviewDrawerTab,
    pub preview_cover: bool,
}

impl crate::Editor {
    /// Open the Player Properties dialog.
    pub fn open_player_properties(&mut self) {
        self.ui.player_properties.open = true;
    }
}

#[derive(Default)]
struct PendingActions {
    update_player: bool,
    update_swipe: bool,
    update_layout: bool,
    caption_patch: Option<serde_json::Value>,
    clear_override: Option<PlayerOverrideField>,
    logo_choice: Option<ImageChoice>,
    cover_choice: Option<ImageChoice>,
    toggle_hide_slide: Option<(String, bool)>,
    resource_actions: crate::resources_ui::ResourceActions,
    update_theme: Option<serde_json::Value>,
    reset_all_strings: bool,
    pending_string_updates: Vec<(String, serde_json::Value)>,
    export_player: bool,
    import_player: bool,
}

/// Draw the Player Properties dialog when open.
pub fn show_player_properties_window(editor: &mut crate::Editor, ctx: &egui::Context) {
    if !editor.ui.player_properties.open {
        return;
    }

    editor
        .ui
        .course_settings
        .sync(&editor.session.course, editor.session.revision);
    editor
        .ui
        .theme_dialog
        .sync(&editor.session.course, editor.session.revision);

    let mut open = true;
    let mut close = false;
    let mut actions = PendingActions::default();
    let bool_names = bool_variable_names(&editor.session.course);

    let area = crate::dialog::dialog_area(ctx);
    let dlg_w = (area.width() - 32.0)
        .clamp(580.0, 900.0)
        .min((area.width() - 24.0).max(320.0));
    let dlg_h = (area.height() - 56.0)
        .clamp(240.0, 580.0)
        .min((area.height() - 48.0).max(200.0));
    Dialog::new(crate::tl!("Player properties"))
        .id(egui::Id::unique("player_properties_dialog"))
        .default_size(egui::vec2(dlg_w, dlg_h))
        .resizable(true)
        .open(&mut open)
        .show_with_footer(ctx, |dialog| {
            let tabs = dialog.ui();
            tabs.horizontal_wrapped(|ui| {
                for tab in PlayerPropertiesTab::ALL {
                    if ui
                        .selectable_label(editor.ui.player_properties.tab == tab, tab.label())
                        .clicked()
                    {
                        editor.ui.player_properties.tab = tab;
                    }
                }
            });
            tabs.separator();

            dialog.body_unscrolled(|ui| {
                let spacing = ui.spacing().item_spacing.x;
                let extra_gap = 4.0;
                let total_gap = spacing + extra_gap;
                let usable_w = ui.available_width().max(420.0);
                let right_w = ((usable_w - total_gap) * 0.37).clamp(220.0, 330.0);
                let left_w = (usable_w - right_w - total_gap).max(200.0);
                let body_h = (ui.available_height() - 60.0).max(120.0);

                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(left_w, body_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            show_left_pane(ui, editor, &bool_names, body_h, &mut actions);
                        },
                    );
                    ui.add_space(extra_gap);
                    ui.allocate_ui_with_layout(
                        egui::vec2(right_w, body_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            show_live_preview(
                                ui,
                                &editor.session.course,
                                &editor.media,
                                &mut editor.ui.player_properties,
                                right_w,
                            );
                        },
                    );
                });
            });

            dialog.footer(|ui| {
                ui.horizontal(|ui| {
                    if crate::primary_button(ui, crate::tl!("Close")).clicked() {
                        close = true;
                    }
                });
            });
        });

    apply_actions(editor, actions);

    if close || !open {
        editor.ui.player_properties.open = false;
    }
}

fn show_left_pane(
    ui: &mut egui::Ui,
    editor: &mut crate::Editor,
    bool_names: &[String],
    body_h: f32,
    actions: &mut PendingActions,
) {
    if editor.ui.player_properties.tab == PlayerPropertiesTab::TextLabels {
        let (reset_all, updates) = show_labels_tab(
            ui,
            &editor.session.course,
            &mut editor.ui.course_settings,
            Some(0.0),
        );
        actions.reset_all_strings = reset_all;
        actions.pending_string_updates = updates;
        return;
    }

    ui.spacing_mut().scroll.floating = false;
    egui::ScrollArea::vertical()
        .id_salt("player_properties_left_scroll")
        .auto_shrink([false, true])
        .max_height(body_h)
        .show(ui, |ui| {
            #[cfg(test)]
            crate::scroll_audit::record_scroll(ui.ctx(), ui.layer_id(), ui.clip_rect(), true, true);
            match editor.ui.player_properties.tab {
                PlayerPropertiesTab::Features => show_features_tab(ui, editor, actions),
                PlayerPropertiesTab::Menu => show_menu_tab(ui, editor, actions),
                PlayerPropertiesTab::Resources => {
                    actions.resource_actions =
                        editor.ui.course_settings.resources.show_resources(ui);
                }
                PlayerPropertiesTab::Glossary => {
                    actions.resource_actions =
                        editor.ui.course_settings.resources.show_glossary(ui);
                }
                PlayerPropertiesTab::ColoursAndEffects => show_colours_tab(ui, editor, actions),
                PlayerPropertiesTab::TextLabels => {}
                PlayerPropertiesTab::Other => show_other_tab(ui, editor, bool_names, actions),
            }
        });
}

fn show_features_tab(ui: &mut egui::Ui, editor: &mut crate::Editor, actions: &mut PendingActions) {
    if let Some(layout) = layout_picker(ui, editor.ui.course_settings.layout) {
        editor.ui.course_settings.layout = layout;
        actions.update_layout = true;
    }
    if editor.ui.course_settings.layout == PlayerLayout::Sidebar
        && (!editor.ui.course_settings.show_bar || !editor.ui.course_settings.show_menu)
    {
        ui.add_space(coursecraft_render::SPACE_SM);
        ui.colored_label(
            coursecraft_render::palette(ui.ctx()).warning,
            crate::tl!(
                "The menu column needs the player bar and the slide menu: turn them on below."
            ),
        );
    }

    ui.add_space(coursecraft_render::SPACE_SM);
    ui.separator();

    if ui
        .checkbox(
            &mut editor.ui.course_settings.show_bar,
            crate::tl!("Player bar"),
        )
        .changed()
    {
        actions.update_player = true;
    }
    actions.clear_override = actions.clear_override.or(slide_override_note(
        ui,
        &editor.session.course,
        PlayerOverrideField::ShowBar,
        None,
    ));

    ui.add_enabled_ui(editor.ui.course_settings.show_bar, |ui| {
        if ui
            .checkbox(
                &mut editor.ui.course_settings.show_nav,
                crate::tl!("Show navigation (Previous / Next buttons)"),
            )
            .on_disabled_hover_text(bar_off_tooltip())
            .changed()
        {
            actions.update_player = true;
        }
        actions.clear_override = actions.clear_override.or(slide_override_note(
            ui,
            &editor.session.course,
            PlayerOverrideField::ShowNav,
            None,
        ));

        if ui
            .checkbox(
                &mut editor.ui.course_settings.swipe_to_navigate,
                crate::tl!("Swipe to navigate"),
            )
            .on_disabled_hover_text(bar_off_tooltip())
            .on_hover_text(crate::tl!(
                "Learners can swipe left for Next and right for Previous. A swipe still needs the navigation buttons and the Next rule, and slides can turn one direction off."
            ))
            .changed()
        {
            actions.update_player = true;
            actions.update_swipe = true;
        }
        actions.clear_override = actions.clear_override.or(slide_override_note(
            ui,
            &editor.session.course,
            PlayerOverrideField::SwipePrev,
            Some("Swipe Previous"),
        ));
        actions.clear_override = actions.clear_override.or(slide_override_note(
            ui,
            &editor.session.course,
            PlayerOverrideField::SwipeNext,
            Some("Swipe Next"),
        ));

        if ui
            .checkbox(
                &mut editor.ui.course_settings.show_menu,
                crate::tl!("Show slide menu (outline)"),
            )
            .on_disabled_hover_text(bar_off_tooltip())
            .changed()
        {
            actions.update_player = true;
        }
        actions.clear_override = actions.clear_override.or(slide_override_note(
            ui,
            &editor.session.course,
            PlayerOverrideField::ShowMenu,
            None,
        ));

        if ui
            .checkbox(
                &mut editor.ui.course_settings.show_seekbar,
                crate::tl!("Show seekbar"),
            )
            .on_disabled_hover_text(bar_off_tooltip())
            .changed()
        {
            actions.update_player = true;
        }
        actions.clear_override = actions.clear_override.or(slide_override_note(
            ui,
            &editor.session.course,
            PlayerOverrideField::ShowSeekbar,
            None,
        ));

        if ui
            .checkbox(
                &mut editor.ui.course_settings.show_speed,
                crate::tl!("Show playback speed"),
            )
            .on_disabled_hover_text(bar_off_tooltip())
            .changed()
        {
            actions.update_player = true;
        }
        if ui
            .checkbox(
                &mut editor.ui.course_settings.show_fullscreen,
                crate::tl!("Show full screen"),
            )
            .on_disabled_hover_text(bar_off_tooltip())
            .changed()
        {
            actions.update_player = true;
        }
        if ui
            .checkbox(
                &mut editor.ui.course_settings.show_transcript,
                crate::tl!("Show notes as transcript"),
            )
            .on_disabled_hover_text(bar_off_tooltip())
            .changed()
        {
            actions.update_player = true;
        }
        ui.horizontal_wrapped(|ui| {
            let cs = &mut editor.ui.course.course_settings;
            for (flag, label) in [
                (&mut cs.show_title, crate::tl!("Title")),
                (&mut cs.show_volume, crate::tl!("Volume")),
                (&mut cs.show_captions, crate::tl!("Captions")),
            ] {
                if ui
                    .checkbox(flag, label)
                    .on_disabled_hover_text(bar_off_tooltip())
                    .changed()
                {
                    actions.update_player = true;
                }
            }
        });
        let form = Form::new(ui, &[crate::tl!("Logo")]);
        if let Some(choice) = image_picker(
            ui,
            &form,
            crate::tl!("Logo"),
            "player_props_logo",
            editor.ui.course_settings.logo.as_deref(),
            &editor.media,
        ) {
            actions.logo_choice = Some(choice);
        }
    });
}

fn show_menu_tab(ui: &mut egui::Ui, editor: &mut crate::Editor, actions: &mut PendingActions) {
    let form = Form::new(ui, &[crate::tl!("Menu access")]);
    form.row(ui, crate::tl!("Menu access"), |ui, _| {
        let mut mode = editor.ui.course_settings.navigation;
        crate::widgets::styled_combo(
            ui,
            "player_props_nav_mode",
            crate::widgets::COMBO_MIN_WIDTH,
        )
        .selected_text(nav_mode_label(mode))
        .show_ui(ui, |ui| {
            for choice in [NavMode::Free, NavMode::Restricted, NavMode::Locked] {
                ui.selectable_value(&mut mode, choice, nav_mode_label(choice));
            }
        })
        .response
        .on_hover_text(crate::tl!(
            "Which slides the learner can open from the slide menu. Next is set by \"Next unlocks\"."
        ));
        if mode != editor.ui.course_settings.navigation {
            editor.ui.course_settings.navigation = mode;
            actions.update_player = true;
        }
    });

    ui.add_space(coursecraft_render::SPACE_SM);
    ui.separator();
    ui.label(
        egui::RichText::new(crate::tl!("Checked slides appear in the player menu."))
            .color(coursecraft_render::palette(ui.ctx()).text_secondary)
            .size(coursecraft_render::SIZE_SMALL),
    );
    ui.add_space(coursecraft_render::SPACE_XS);

    for (scene_idx, scene) in editor.session.course.scenes.iter().enumerate() {
        let scene_title = if scene.title.trim().is_empty() {
            let n = scene_idx.saturating_add(1).to_string();
            craft_i18n::fmt(crate::tl!("Scene {n}"), &[("n", n.as_str())])
        } else {
            scene.title.clone()
        };
        ui.strong(scene_title);
        ui.indent(("player_props_menu_scene", scene.id.as_str()), |ui| {
            for slide in &scene.slides {
                let mut shown = !slide.hide_from_menu;
                let slide_title = if slide.title.trim().is_empty() {
                    slide.id.as_str()
                } else {
                    slide.title.as_str()
                };
                if ui.checkbox(&mut shown, slide_title).changed() {
                    actions.toggle_hide_slide = Some((slide.id.clone(), !shown));
                }
            }
        });
    }
}

fn show_colours_tab(ui: &mut egui::Ui, editor: &mut crate::Editor, actions: &mut PendingActions) {
    let mode = editor.session.course.theme.player.mode;
    let mut theme_patch = serde_json::Map::new();
    let mut preset_clicked = false;
    crate::properties::inspector_row(ui, "Chrome mode", |ui| {
        ui.horizontal(|ui| {
            for (preset, label, bar, bar_text) in [
                (
                    ChromeMode::Dark,
                    crate::tl!("Dark"),
                    coursecraft_course::default_bar_color().0,
                    coursecraft_course::default_bar_text_color().0,
                ),
                (
                    ChromeMode::Light,
                    crate::tl!("Light"),
                    LIGHT_BAR_COLOR.to_owned(),
                    LIGHT_BAR_TEXT_COLOR.to_owned(),
                ),
            ] {
                if ui.selectable_label(mode == preset, label).clicked() {
                    editor.ui.theme_dialog.bar = bar.clone();
                    editor.ui.theme_dialog.bar_text = bar_text.clone();
                    theme_patch.insert("player_mode".to_owned(), serde_json::json!(preset));
                    theme_patch.insert("bar".to_owned(), serde_json::Value::String(bar));
                    theme_patch.insert("bar_text".to_owned(), serde_json::Value::String(bar_text));
                    preset_clicked = true;
                }
            }
        });
    });

    let (cr_bar, valid_bar) = show_color_field(
        ui,
        "Bar fill",
        &mut editor.ui.theme_dialog.bar,
        "player_props_bar",
    );
    if !preset_clicked
        && is_committed(&cr_bar, ui)
        && valid_bar
        && editor.ui.theme_dialog.bar.trim() != editor.session.course.theme.player.bar.0
    {
        theme_patch.insert(
            "bar".to_owned(),
            serde_json::Value::String(editor.ui.theme_dialog.bar.trim().to_owned()),
        );
    }

    let (cr_text, valid_text) = show_color_field(
        ui,
        "Bar text",
        &mut editor.ui.theme_dialog.bar_text,
        "player_props_bar_text",
    );
    if !preset_clicked
        && is_committed(&cr_text, ui)
        && valid_text
        && editor.ui.theme_dialog.bar_text.trim() != editor.session.course.theme.player.bar_text.0
    {
        theme_patch.insert(
            "bar_text".to_owned(),
            serde_json::Value::String(editor.ui.theme_dialog.bar_text.trim().to_owned()),
        );
    }

    let (cr_acc, valid_acc) = show_color_field(
        ui,
        "Accent colour",
        &mut editor.ui.theme_dialog.accent,
        "player_props_accent",
    );
    if is_committed(&cr_acc, ui)
        && valid_acc
        && editor.ui.theme_dialog.accent.trim() != editor.session.course.theme.accent.0
    {
        theme_patch.insert(
            "accent".to_owned(),
            serde_json::Value::String(editor.ui.theme_dialog.accent.trim().to_owned()),
        );
    }

    if !theme_patch.is_empty() {
        actions.update_theme = Some(serde_json::Value::Object(theme_patch));
    }

    ui.add_space(coursecraft_render::SPACE_SM);
    ui.separator();
    ui.heading(crate::tl!("Captions"));
    ui.label(crate::tl!(
        "How captions look by default. Learners can still make them larger from the Aa button in the player."
    ));
    let form = Form::new(
        ui,
        &[
            crate::tl!("Caption font"),
            crate::tl!("Caption size"),
            crate::tl!("Text colour"),
            crate::tl!("Box colour"),
            crate::tl!("Box opacity"),
            crate::tl!("Position"),
        ],
    );
    actions.caption_patch = show_caption_style_rows(ui, &form, editor);
}

fn show_other_tab(
    ui: &mut egui::Ui,
    editor: &mut crate::Editor,
    bool_names: &[String],
    actions: &mut PendingActions,
) {
    let form = Form::new(
        ui,
        &[
            crate::tl!("Seekbar"),
            crate::tl!("Next unlocks"),
            crate::tl!("Cover image"),
        ],
    );
    form.row(ui, crate::tl!("Seekbar"), |ui, _| {
        let mut mode = editor.ui.course_settings.seekbar;
        let seekbar_enabled =
            editor.ui.course_settings.show_bar && editor.ui.course_settings.show_seekbar;
        let disabled_tip = if !editor.ui.course_settings.show_bar {
            bar_off_tooltip()
        } else {
            crate::tl!("Turn \"Show seekbar\" on to use this")
        };
        ui.add_enabled_ui(seekbar_enabled, |ui| {
            crate::widgets::styled_combo(
                ui,
                "player_props_seekbar",
                crate::widgets::COMBO_MIN_WIDTH,
            )
            .selected_text(seekbar_label(mode))
            .show_ui(ui, |ui| {
                for choice in [
                    SeekbarBehaviour::Free,
                    SeekbarBehaviour::Locked,
                    SeekbarBehaviour::UntilTimelineEnds,
                ] {
                    ui.selectable_value(&mut mode, choice, seekbar_label(choice))
                        .on_hover_text(seekbar_hint(choice));
                }
            })
            .response
            .on_hover_text(seekbar_hint(mode))
            .on_disabled_hover_text(disabled_tip);
        });
        if mode != editor.ui.course_settings.seekbar {
            editor.ui.course_settings.seekbar = mode;
            actions.update_player = true;
        }
    });

    form.row(ui, crate::tl!("Next unlocks"), |ui, _| {
        let current = editor.ui.course_settings.next_requires.clone();
        if let Some(Some(rule)) = next_rule_editor(
            ui,
            "player_props_next_requires",
            Some(&current),
            false,
            false,
            bool_names,
        ) {
            editor.ui.course_settings.next_requires = rule;
            actions.update_player = true;
        }
    });
    actions.clear_override = actions.clear_override.or(slide_override_note(
        ui,
        &editor.session.course,
        PlayerOverrideField::NextRequires,
        None,
    ));

    if let Some(choice) = image_picker(
        ui,
        &form,
        crate::tl!("Cover image"),
        "player_props_cover",
        editor.ui.course_settings.cover.as_deref(),
        &editor.media,
    ) {
        actions.cover_choice = Some(choice);
    }

    ui.add_space(coursecraft_render::SPACE_SM);
    ui.separator();
    ui.horizontal(|ui| {
        if ui.button(crate::tl!("Save Player…")).clicked() {
            actions.export_player = true;
        }
        if ui.button(crate::tl!("Import Player…")).clicked() {
            actions.import_player = true;
        }
    });
}

fn apply_actions(editor: &mut crate::Editor, actions: PendingActions) {
    if actions.update_player {
        let params = course_player_params(&editor.ui.course_settings, actions.update_swipe);
        editor.run("course.set_player", params);
    }
    run_caption_patch(editor, actions.caption_patch);
    if actions.update_layout {
        editor.run(
            "course.set_player",
            serde_json::json!({ "layout": editor.ui.course_settings.layout }),
        );
    }
    if let Some(field) = actions.clear_override {
        editor.run(
            "course.clear_slide_player_overrides",
            serde_json::json!({ "field": field.key() }),
        );
    }
    for (target, choice) in [
        (crate::PlayerImage::Logo, actions.logo_choice),
        (crate::PlayerImage::Cover, actions.cover_choice),
    ] {
        let key = target.key();
        match choice {
            Some(ImageChoice::Set(src)) => {
                editor.run("course.set_player", serde_json::json!({ key: src }));
            }
            Some(ImageChoice::Clear) => {
                editor.run("course.set_player", serde_json::json!({ key: null }));
            }
            Some(ImageChoice::Add) => {
                editor.request(crate::EditorRequest::PickPlayerImage { target });
            }
            None => {}
        }
    }
    if let Some((slide, hide)) = actions.toggle_hide_slide {
        editor.run(
            "slide.update",
            serde_json::json!({ "slide": slide, "hide_from_menu": hide }),
        );
    }
    for (id, params) in actions.resource_actions.runs {
        editor.run(id, params);
    }
    if let Some(resource) = actions.resource_actions.pick_file {
        editor.request(crate::EditorRequest::PickResourceFile { resource });
    }
    if let Some(params) = actions.update_theme {
        editor.run("course.set_theme", params);
    }
    apply_string_updates(
        editor,
        actions.reset_all_strings,
        actions.pending_string_updates,
    );
    if actions.export_player {
        export_player_preset(editor);
    }
    if actions.import_player {
        editor.request(crate::EditorRequest::ImportPlayerSettings);
    }
}

fn show_live_preview(
    ui: &mut egui::Ui,
    course: &Course,
    _media: &[(String, std::sync::Arc<[u8]>)],
    state: &mut PlayerPropertiesState,
    preview_w: f32,
) {
    let p = coursecraft_render::palette(ui.ctx());
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.horizontal(|ui| {
        ui.strong(crate::tl!("Live preview"));
        ui.add_space(8.0);
        ui.checkbox(&mut state.preview_cover, crate::tl!("Start screen"));
    });

    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.spacing_mut().button_padding = egui::vec2(4.0, 2.0);
        ui.spacing_mut().interact_size.y = 24.0;
        ui.horizontal_wrapped(|ui| {
            for tab in PreviewDrawerTab::ALL {
                ui.selectable_value(&mut state.preview_drawer, tab, tab.label(course));
            }
        });
    });

    let chrome = ChromePalette::for_course(course);
    let bar_bg = coursecraft_render::parse_color(&course.theme.player.bar).unwrap_or(p.raised);
    let bar_fg = coursecraft_render::parse_color(&course.theme.player.bar_text).unwrap_or(p.text);
    let accent = coursecraft_render::parse_color(&course.theme.accent).unwrap_or(p.accent);
    let slide_bg =
        coursecraft_render::parse_color(&course.theme.background).unwrap_or(egui::Color32::WHITE);
    let slide_fg =
        coursecraft_render::parse_color(&course.theme.text).unwrap_or(egui::Color32::BLACK);

    egui::Frame::new()
        .fill(chrome.ground)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::same(5))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let inner_w = (preview_w - 12.0).max(180.0);
            ui.set_max_width(inner_w);
            let show_sidebar = course.player.layout == PlayerLayout::Sidebar
                && course.player.show_bar
                && course.player.show_menu
                && !state.preview_cover;

            ui.horizontal_top(|ui| {
                let sidebar_w = if show_sidebar { 104.0 } else { 0.0 };
                let sidebar_gap = if show_sidebar { 6.0 } else { 0.0 };
                if show_sidebar {
                    egui::Frame::new()
                        .fill(chrome.drawer_bg)
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(egui::Margin::same(4))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(sidebar_w - 8.0);
                                ui.set_max_width(sidebar_w - 8.0);
                                ui.set_min_height(36.0);
                                show_preview_drawer_contents(
                                    ui,
                                    course,
                                    chrome,
                                    state.preview_drawer,
                                );
                            });
                        });
                    ui.add_space(sidebar_gap);
                }

                let stage_w = (inner_w - sidebar_w - sidebar_gap - 10.0).max(80.0);
                egui::Frame::new()
                    .fill(slide_bg)
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(egui::Margin::same(5))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(stage_w);
                            ui.set_max_width(stage_w);
                            ui.set_min_height(36.0);
                            show_preview_stage(
                                ui,
                                course,
                                chrome,
                                accent,
                                slide_fg,
                                state,
                                !show_sidebar,
                            );
                        });
                    });
            });

            if course.player.show_bar {
                ui.add_space(3.0);
                show_preview_bar(ui, course, bar_bg, bar_fg, accent, inner_w);
            }
        });
}

fn show_preview_stage(
    ui: &mut egui::Ui,
    course: &Course,
    chrome: ChromePalette,
    accent: egui::Color32,
    slide_fg: egui::Color32,
    state: &PlayerPropertiesState,
    show_classic_drawer: bool,
) {
    if state.preview_cover {
        let title = if course.title.trim().is_empty() {
            crate::tl!("Untitled course")
        } else {
            course.title.as_str()
        };
        ui.vertical_centered(|ui| {
            ui.add_space(28.0);
            ui.label(
                egui::RichText::new(title)
                    .color(slide_fg)
                    .size(coursecraft_render::SIZE_HEADING),
            );
            if let Some(cover) = course.player.cover.as_deref() {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(cover)
                            .color(slide_fg)
                            .size(coursecraft_render::SIZE_SMALL),
                    )
                    .truncate(),
                );
            }
            ui.add_space(10.0);
            let play_fg = contrast_bw(accent);
            egui::Frame::new()
                .fill(accent)
                .corner_radius(CornerRadius::same(4))
                .inner_margin(egui::Margin::symmetric(14, 6))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(course.chrome_string("startCourse"))
                            .color(play_fg)
                            .strong(),
                    );
                });
        });
        return;
    }

    if course.player.show_captions && course.player.caption_style.position == CaptionPosition::Top {
        show_preview_caption(ui, course);
        ui.add_space(3.0);
    }

    let first_slide = course
        .scenes
        .first()
        .and_then(|s| s.slides.first())
        .map(|s| {
            if s.title.trim().is_empty() {
                s.id.as_str()
            } else {
                s.title.as_str()
            }
        })
        .unwrap_or_else(|| crate::tl!("Slide 1"));
    ui.add(
        egui::Label::new(
            egui::RichText::new(first_slide)
                .color(slide_fg)
                .strong()
                .size(coursecraft_render::SIZE_BODY_STRONG),
        )
        .truncate(),
    );
    ui.add_space(3.0);

    if show_classic_drawer {
        egui::Frame::new()
            .fill(chrome.drawer_bg)
            .stroke(Stroke::new(1.0, chrome.drawer_tertiary))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(egui::Margin::same(4))
            .show(ui, |ui| {
                show_preview_drawer_contents(ui, course, chrome, state.preview_drawer);
            });
    }

    if course.player.show_captions
        && course.player.caption_style.position == CaptionPosition::Bottom
    {
        ui.add_space(3.0);
        show_preview_caption(ui, course);
    }
}

fn show_preview_caption(ui: &mut egui::Ui, course: &Course) {
    let style = &course.player.caption_style;
    let base_bg =
        coursecraft_render::parse_color(&coursecraft_course::Color(style.background_color.clone()))
            .unwrap_or(egui::Color32::BLACK);
    let alpha = (f32::from(style.background_opacity.min(100)) * 2.55).round() as u8;
    let cap_bg =
        egui::Color32::from_rgba_unmultiplied(base_bg.r(), base_bg.g(), base_bg.b(), alpha);
    let cap_fg =
        coursecraft_render::parse_color(&coursecraft_course::Color(style.text_color.clone()))
            .unwrap_or(egui::Color32::WHITE);
    egui::Frame::new()
        .fill(cap_bg)
        .corner_radius(CornerRadius::same(3))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(crate::tl!("Sample closed caption text"))
                        .color(cap_fg)
                        .size(coursecraft_render::SIZE_SMALL),
                )
                .truncate(),
            );
        });
}

fn show_preview_drawer_contents(
    ui: &mut egui::Ui,
    course: &Course,
    chrome: ChromePalette,
    tab: PreviewDrawerTab,
) {
    ui.label(
        egui::RichText::new(tab.label(course))
            .color(chrome.drawer_text)
            .strong()
            .size(coursecraft_render::SIZE_SMALL),
    );
    ui.add_space(3.0);
    match tab {
        PreviewDrawerTab::Menu => {
            let mut shown = 0usize;
            for scene in &course.scenes {
                for slide in &scene.slides {
                    if slide.hide_from_menu {
                        continue;
                    }
                    let title = if slide.title.trim().is_empty() {
                        slide.id.as_str()
                    } else {
                        slide.title.as_str()
                    };
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("• {title}"))
                                .color(chrome.drawer_secondary)
                                .size(coursecraft_render::SIZE_SMALL),
                        )
                        .truncate(),
                    );
                    shown += 1;
                    if shown >= 3 {
                        return;
                    }
                }
            }
            if shown == 0 {
                ui.label(
                    egui::RichText::new(crate::tl!("No visible slides"))
                        .color(chrome.drawer_tertiary)
                        .size(coursecraft_render::SIZE_SMALL),
                );
            }
        }
        PreviewDrawerTab::Resources => {
            if course.resources.is_empty() {
                ui.label(
                    egui::RichText::new(crate::tl!("No resources"))
                        .color(chrome.drawer_tertiary)
                        .size(coursecraft_render::SIZE_SMALL),
                );
            } else {
                for res in course.resources.iter().take(4) {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("• {}", res.title))
                                .color(chrome.drawer_secondary)
                                .size(coursecraft_render::SIZE_SMALL),
                        )
                        .truncate(),
                    );
                }
            }
        }
        PreviewDrawerTab::Glossary => {
            if course.glossary.is_empty() {
                ui.label(
                    egui::RichText::new(crate::tl!("No glossary terms"))
                        .color(chrome.drawer_tertiary)
                        .size(coursecraft_render::SIZE_SMALL),
                );
            } else {
                for entry in course.glossary.iter().take(4) {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("• {}", entry.term))
                                .color(chrome.drawer_secondary)
                                .size(coursecraft_render::SIZE_SMALL),
                        )
                        .truncate(),
                    );
                }
            }
        }
        PreviewDrawerTab::Notes => {
            let notes = course
                .scenes
                .first()
                .and_then(|s| s.slides.first())
                .map(|s| s.notes.trim())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| course.chrome_string("transcriptEmpty"));
            let snippet = preview_notes_snippet(notes, 100);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(snippet)
                        .color(chrome.drawer_secondary)
                        .size(coursecraft_render::SIZE_SMALL),
                )
                .truncate(),
            );
        }
    }
}

fn preview_notes_snippet(notes: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut count = 0usize;
    let mut truncated = false;
    for word in notes.split_whitespace() {
        if count > 0 {
            if count >= max_chars {
                truncated = true;
                break;
            }
            out.push(' ');
            count = count.saturating_add(1);
        }
        for ch in word.chars() {
            if count >= max_chars {
                truncated = true;
                break;
            }
            out.push(ch);
            count = count.saturating_add(1);
        }
        if truncated {
            break;
        }
    }
    if truncated {
        out.push('…');
    }
    out
}

fn show_preview_bar(
    ui: &mut egui::Ui,
    course: &Course,
    bar_bg: egui::Color32,
    bar_fg: egui::Color32,
    accent: egui::Color32,
    max_w: f32,
) {
    egui::Frame::new()
        .fill(bar_bg)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 14.0;
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.set_width((max_w - 16.0).max(80.0));
            ui.set_max_width((max_w - 16.0).max(80.0));
            if course.player.logo.is_some() || course.player.show_title {
                ui.horizontal(|ui| {
                    if course.player.logo.is_some() {
                        ui.label(
                            egui::RichText::new("[Logo]")
                                .color(bar_fg)
                                .size(coursecraft_render::SIZE_SMALL),
                        );
                    }
                    if course.player.show_title {
                        let title = if course.title.trim().is_empty() {
                            crate::tl!("Course")
                        } else {
                            course.title.as_str()
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(title)
                                    .color(bar_fg)
                                    .strong()
                                    .size(coursecraft_render::SIZE_SMALL),
                            )
                            .truncate(),
                        );
                    }
                });
            }
            ui.horizontal(|ui| {
                if course.player.show_menu && course.player.layout == PlayerLayout::Classic {
                    ui.label(
                        egui::RichText::new(course.chrome_string("tabMenu"))
                            .color(bar_fg)
                            .size(coursecraft_render::SIZE_SMALL),
                    );
                }
                if course.player.show_seekbar {
                    let (bar_rect, _) =
                        ui.allocate_exact_size(egui::vec2(38.0, 6.0), egui::Sense::hover());
                    let painter = ui.painter();
                    painter.rect_filled(
                        bar_rect,
                        CornerRadius::same(3),
                        bar_fg.gamma_multiply(0.25),
                    );
                    let fill_rect = egui::Rect::from_min_size(
                        bar_rect.min,
                        egui::vec2(bar_rect.width() * 0.45, bar_rect.height()),
                    );
                    painter.rect_filled(fill_rect, CornerRadius::same(3), accent);
                    if course.player.seekbar != SeekbarBehaviour::Free {
                        painter.rect_stroke(
                            bar_rect,
                            CornerRadius::same(3),
                            Stroke::new(1.0, bar_fg.gamma_multiply(0.6)),
                            StrokeKind::Outside,
                        );
                    }
                }
                if course.player.show_speed {
                    ui.label(
                        egui::RichText::new("1x")
                            .color(bar_fg)
                            .size(coursecraft_render::SIZE_SMALL),
                    );
                }
                if course.player.show_volume {
                    ui.label(
                        egui::RichText::new("Vol")
                            .color(bar_fg)
                            .size(coursecraft_render::SIZE_SMALL),
                    );
                }
                if course.player.show_captions {
                    ui.label(
                        egui::RichText::new("CC")
                            .color(bar_fg)
                            .size(coursecraft_render::SIZE_SMALL),
                    );
                }
                if course.player.show_fullscreen {
                    ui.label(
                        egui::RichText::new("FS")
                            .color(bar_fg)
                            .size(coursecraft_render::SIZE_SMALL),
                    );
                }
            });
            if course.player.show_nav {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(course.chrome_string("previousSlide"))
                                .color(bar_fg)
                                .size(coursecraft_render::SIZE_SMALL),
                        )
                        .truncate(),
                    );
                    ui.label(
                        egui::RichText::new("·")
                            .color(bar_fg)
                            .size(coursecraft_render::SIZE_SMALL),
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(course.chrome_string("nextSlide"))
                                .color(bar_fg)
                                .size(coursecraft_render::SIZE_SMALL),
                        )
                        .truncate(),
                    );
                });
            }
        });
}

fn contrast_bw(color: egui::Color32) -> egui::Color32 {
    if (u32::from(color.r()) * 299 + u32::from(color.g()) * 587 + u32::from(color.b()) * 114)
        > 150_000
    {
        egui::Color32::BLACK
    } else {
        egui::Color32::WHITE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ribbon::{
        self,
        spec::{Action, UiAction},
    };
    use crate::scroll_audit;
    use crate::test_harness::TestHarness;
    use coursecraft_course::{ChromeMode, Course, PlayerLayout};

    fn hello() -> Course {
        Course::from_json(include_str!("../../../examples/hello-course/course.json"))
            .expect("hello course")
    }

    #[test]
    fn m90_t5_player_properties_tabs_and_commands() {
        let mut h = TestHarness::new_with_size(hello(), (1280.0, 900.0));
        let mut requests = Vec::new();
        ribbon::dispatch_action(
            &mut h.editor,
            Action::Ui(UiAction::Player),
            &h.ctx,
            &mut requests,
        );
        assert!(h.editor.ui.player_properties.open);
        h.idle_frame();
        h.idle_frame();

        for tab in PlayerPropertiesTab::ALL {
            h.editor.ui.player_properties.tab = tab;
            h.idle_frame();
            assert!(
                h.editor.ui.player_properties.open,
                "dialog closed unexpectedly on tab {:?}",
                tab.label()
            );
            assert!(
                h.find_text(tab.label()).is_some(),
                "tab {:?} missing",
                tab.label()
            );
        }

        // Toggle show_seekbar in Features tab via UI checkbox.
        h.editor.ui.player_properties.tab = PlayerPropertiesTab::Features;
        h.idle_frame();
        let mut seekbar_pos = None;
        for _ in 0..5 {
            if let Some((pos, clip)) = h.find_text_clipped("Show seekbar")
                && clip.contains(pos)
            {
                seekbar_pos = Some(pos);
                break;
            }
            let anchor = h
                .find_text("Player bar")
                .or_else(|| h.find_text("Classic"))
                .expect("Features pane anchor");
            h.scroll_over(anchor, -160.0);
            h.idle_frame();
        }
        let seekbar_pos = seekbar_pos.expect("Show seekbar checkbox");
        let before_seekbar = h.editor.session.course.player.show_seekbar;
        h.click_at(seekbar_pos);
        h.idle_frame();
        assert_ne!(
            h.editor.session.course.player.show_seekbar, before_seekbar,
            "toggling Show seekbar should update course.player"
        );
        assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
        assert_eq!(h.editor.session.course.player.show_seekbar, before_seekbar);

        // Toggle hide_from_menu in Menu tab.
        h.editor.ui.player_properties.tab = PlayerPropertiesTab::Menu;
        h.idle_frame();
        let first_slide = &h.editor.session.course.scenes[0].slides[0];
        let slide_id = first_slide.id.clone();
        let slide_title = first_slide.title.clone();
        let before_hide = first_slide.hide_from_menu;
        let menu_hint = h
            .find_text("Checked slides appear in the player menu.")
            .expect("menu hint");
        let slide_pos = h
            .find_texts(&slide_title)
            .into_iter()
            .find(|p| p.y > menu_hint.y && p.x < menu_hint.x + 250.0)
            .expect("slide checkbox in Menu tab");
        h.click_at(slide_pos);
        h.idle_frame();
        let after_hide = h.editor.session.course.scenes[0].slides[0].hide_from_menu;
        assert_ne!(
            after_hide, before_hide,
            "clicking slide {slide_id} in Menu tab should toggle hide_from_menu"
        );
        assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
        assert_eq!(
            h.editor.session.course.scenes[0].slides[0].hide_from_menu,
            before_hide
        );

        // Change chrome mode in Colours and effects tab.
        h.editor.ui.player_properties.tab = PlayerPropertiesTab::ColoursAndEffects;
        h.idle_frame();
        let before_mode = h.editor.session.course.theme.player.mode;
        let target_mode = match before_mode {
            ChromeMode::Dark => ChromeMode::Light,
            ChromeMode::Light => ChromeMode::Dark,
        };
        let label = match target_mode {
            ChromeMode::Dark => "Dark",
            ChromeMode::Light => "Light",
        };
        let mode_pos = h.find_text(label).expect("chrome mode preset");
        h.click_at(mode_pos);
        h.idle_frame();
        assert_eq!(h.editor.session.course.theme.player.mode, target_mode);
        assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
        assert_eq!(h.editor.session.course.theme.player.mode, before_mode);
    }

    #[test]
    fn m90_t5_player_properties_live_preview_reflects_chrome_and_labels() {
        let mut h = TestHarness::new_with_size(hello(), (1280.0, 900.0));
        h.editor.open_player_properties();
        // Stay on Features (not TextLabels) so "Continue →" can only come from the live preview.
        h.editor.ui.player_properties.tab = PlayerPropertiesTab::Features;
        h.idle_frame();

        h.editor.run(
            "course.set_strings",
            serde_json::json!({ "strings": { "nextSlide": "Continue →" } }),
        );
        h.idle_frame();
        assert!(
            h.find_text("Continue →").is_some(),
            "live preview should render updated nextSlide label"
        );

        for mode in [ChromeMode::Dark, ChromeMode::Light] {
            h.editor.run(
                "course.set_theme",
                serde_json::json!({ "player_mode": mode }),
            );
            for layout in [PlayerLayout::Classic, PlayerLayout::Sidebar] {
                h.editor.run(
                    "course.set_player",
                    serde_json::json!({ "layout": layout, "show_bar": true }),
                );
                h.idle_frame();
                let scrolls = scroll_audit::last_recorded_scrolls(&h.ctx);
                let vertical_in_dialog: Vec<_> = scrolls
                    .iter()
                    .filter(|s| s.vertical && s.from_dialog_body)
                    .collect();
                assert!(
                    vertical_in_dialog.len() <= 1,
                    "expected at most 1 vertical scroll area in Player Properties, got {}: {:?}",
                    vertical_in_dialog.len(),
                    vertical_in_dialog
                );
            }
            h.editor.run(
                "course.set_player",
                serde_json::json!({ "show_bar": false }),
            );
            h.idle_frame();
        }
    }

    #[test]
    fn m90_t5_player_properties_left_pane_buttons_visible_and_layout_clean() {
        for size in [(1280.0, 900.0), (1024.0, 600.0)] {
            let mut h = TestHarness::new_with_size(hello(), size);
            assert!(
                h.editor
                    .run(
                        "resource.add",
                        serde_json::json!({
                            "title": "Guide",
                            "target": { "kind": "url", "url": "https://a.co" }
                        }),
                    )
                    .is_some()
            );
            assert!(
                h.editor
                    .run(
                        "glossary.add",
                        serde_json::json!({
                            "term": "SCORM",
                            "definition": "Sharable Content Object Reference Model"
                        }),
                    )
                    .is_some()
            );
            assert!(
                h.editor
                    .run(
                        "course.set_strings",
                        serde_json::json!({ "strings": { "play": "Start now" } }),
                    )
                    .is_some()
            );

            h.editor.open_player_properties();
            h.idle_frame();
            h.idle_frame();

            for tab in PlayerPropertiesTab::ALL {
                h.editor.ui.player_properties.tab = tab;
                let report = h.layout_report(1);
                assert!(
                    report.findings.is_empty(),
                    "layout findings on tab {:?} at {:?}: {:?}",
                    tab,
                    size,
                    report.findings
                );
            }

            // TextLabels: Reset button is visible inside its clip rect and resets the override.
            h.editor.ui.player_properties.tab = PlayerPropertiesTab::TextLabels;
            h.idle_frame();
            let (reset_pos, reset_clip) = h
                .find_text_clipped("Reset")
                .expect("Reset button in TextLabels");
            assert!(
                reset_clip.contains(reset_pos),
                "Reset button at {:?} clipped by {:?} at {:?}",
                reset_pos,
                reset_clip,
                size
            );
            h.click_at(reset_pos);
            h.idle_frame();
            assert!(
                !h.editor.session.course.strings.contains_key("play"),
                "clicking Reset should clear the play override at {:?}",
                size
            );

            // Resources: remove ("✕") button is visible inside its clip rect and removes the entry.
            h.editor.ui.player_properties.tab = PlayerPropertiesTab::Resources;
            h.idle_frame();
            let (remove_pos, remove_clip) = h
                .find_text_clipped("✕")
                .expect("Remove button in Resources");
            assert!(
                remove_clip.contains(remove_pos),
                "Remove button at {:?} clipped by {:?} at {:?}",
                remove_pos,
                remove_clip,
                size
            );
            h.click_at(remove_pos);
            h.idle_frame();
            assert!(
                h.editor.session.course.resources.is_empty(),
                "clicking ✕ should remove the resource at {:?}",
                size
            );
        }
    }

    #[test]
    fn m90_t5_player_properties_preset_click_with_focused_color_field() {
        let mut h = TestHarness::new_with_size(hello(), (1280.0, 900.0));
        h.editor.run(
            "course.set_theme",
            serde_json::json!({ "player_mode": "dark" }),
        );
        h.editor.open_player_properties();
        h.editor.ui.player_properties.tab = PlayerPropertiesTab::ColoursAndEffects;
        h.idle_frame();
        h.idle_frame();

        // Focus the Bar fill text field first, then click the Light preset.
        let bar_hex = h.editor.session.course.theme.player.bar.0.clone();
        let bar_pos = h
            .find_text(&bar_hex)
            .expect("Bar fill hex input in Colours and effects");
        h.click_at(bar_pos);
        h.idle_frame();

        let light_pos = h.find_text("Light").expect("Light preset button");
        h.click_at(light_pos);
        h.idle_frame();

        let player_theme = &h.editor.session.course.theme.player;
        assert_eq!(player_theme.mode, ChromeMode::Light);
        assert_eq!(player_theme.bar.0, LIGHT_BAR_COLOR);
        assert_eq!(player_theme.bar_text.0, LIGHT_BAR_TEXT_COLOR);
    }

    #[test]
    fn m90_t5_player_properties_preview_strings_captions_and_long_notes() {
        let mut h = TestHarness::new_with_size(hello(), (1280.0, 900.0));
        h.editor.run(
            "course.set_strings",
            serde_json::json!({
                "strings": {
                    "tabTranscript": "Audio notes",
                    "startCourse": "Begin course",
                    "transcriptEmpty": "Nothing written yet."
                }
            }),
        );
        h.editor.run(
            "course.set_player",
            serde_json::json!({ "cover": "media/cover.png" }),
        );
        h.editor.open_player_properties();
        h.editor.ui.player_properties.tab = PlayerPropertiesTab::Features;
        h.editor.ui.player_properties.preview_drawer = PreviewDrawerTab::Notes;
        h.idle_frame();
        h.idle_frame();

        assert!(
            h.find_text("Audio notes").is_some(),
            "live preview should use tabTranscript chrome string"
        );
        assert!(
            h.find_text("Nothing written yet.").is_some(),
            "live preview empty notes should use transcriptEmpty chrome string"
        );

        // Start screen uses startCourse chrome string and passes layout/contrast checks.
        h.editor.ui.player_properties.preview_cover = true;
        h.idle_frame();
        assert!(
            h.find_text("Begin course").is_some(),
            "start screen preview should use startCourse chrome string"
        );
        let cover_report = h.layout_report(1);
        assert!(
            cover_report.findings.is_empty(),
            "start screen layout findings: {:?}",
            cover_report.findings
        );

        // Caption position Top vs Bottom moves the caption box above/below the slide title.
        h.editor.ui.player_properties.preview_cover = false;
        let first_slide_title = h.editor.session.course.scenes[0].slides[0].title.clone();
        h.editor.run(
            "course.set_player",
            serde_json::json!({
                "show_captions": true,
                "caption_style": { "position": "top", "background_opacity": 0 }
            }),
        );
        h.idle_frame();
        let cap_top = h
            .find_text("Sample closed caption text")
            .expect("caption box at top");
        let title_y_top = h
            .find_text_last(&first_slide_title)
            .expect("slide title in preview")
            .y;
        assert!(
            cap_top.y < title_y_top,
            "caption at Top ({}) should sit above slide title ({})",
            cap_top.y,
            title_y_top
        );

        h.editor.run(
            "course.set_player",
            serde_json::json!({
                "caption_style": { "position": "bottom", "background_opacity": 78 }
            }),
        );
        h.idle_frame();
        let cap_bottom = h
            .find_text("Sample closed caption text")
            .expect("caption box at bottom");
        let title_y_bottom = h
            .find_text_last(&first_slide_title)
            .expect("slide title in preview")
            .y;
        assert!(
            cap_bottom.y > title_y_bottom,
            "caption at Bottom ({}) should sit below slide title ({})",
            cap_bottom.y,
            title_y_bottom
        );

        // Long multi-paragraph notes must not push the live preview bar out of bounds.
        let slide_id = h.editor.session.course.scenes[0].slides[0].id.clone();
        let long_notes =
            "Paragraph of slide notes explaining the concept in detail.\n\n".repeat(12);
        h.editor.run(
            "slide.update",
            serde_json::json!({ "slide": slide_id, "notes": long_notes }),
        );
        h.editor.ui.player_properties.preview_drawer = PreviewDrawerTab::Notes;
        let notes_report = h.layout_report(1);
        assert!(
            notes_report.findings.is_empty(),
            "long notes preview layout findings: {:?}",
            notes_report.findings
        );
        let (next_pos, next_clip) = h
            .find_text_clipped("Next slide")
            .expect("live preview bar Next slide label");
        assert!(
            next_clip.contains(next_pos),
            "live preview bar clipped by long notes: pos={next_pos:?}, clip={next_clip:?}"
        );
    }

    #[test]
    fn m90_t5_player_properties_draws_strings_through_tl() {
        let mut h = TestHarness::new_with_size(hello(), (1280.0, 900.0));
        h.editor.set_language("pseudo");
        h.editor.open_player_properties();
        h.editor.ui.player_properties.tab = PlayerPropertiesTab::Features;
        h.idle_frame();
        h.idle_frame();

        for text in [
            "Player properties",
            "Features",
            "Colours and effects",
            "Text labels",
            "Other",
            "Live preview",
            "Start screen",
            "Close",
            "Player bar",
            "Show navigation (Previous / Next buttons)",
        ] {
            assert!(
                h.find_text(&format!("⟦{text}⟧")).is_some(),
                "{text:?} not drawn through tl! in Player Properties"
            );
            assert!(
                h.find_text(text).is_none(),
                "{text:?} drawn without tl! in Player Properties"
            );
        }

        h.editor.ui.player_properties.tab = PlayerPropertiesTab::Menu;
        h.idle_frame();
        assert!(
            h.find_text("⟦Checked slides appear in the player menu.⟧")
                .is_some()
        );

        h.editor.ui.player_properties.tab = PlayerPropertiesTab::ColoursAndEffects;
        h.idle_frame();
        for text in ["Chrome mode", "Dark", "Light", "Bar fill", "Box opacity"] {
            assert!(
                h.find_text(&format!("⟦{text}⟧")).is_some(),
                "{text:?} not drawn through tl! in Colours and effects"
            );
        }

        h.editor.ui.player_properties.tab = PlayerPropertiesTab::Other;
        h.idle_frame();
        for text in ["Save Player…", "Import Player…"] {
            assert!(
                h.find_text(&format!("⟦{text}⟧")).is_some(),
                "{text:?} not drawn through tl! in Other"
            );
        }

        h.editor.set_language("en");
    }
}
