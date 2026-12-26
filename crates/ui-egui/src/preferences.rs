//! Preferences window, in side categories: General, Appearance, Editing, Saving and
//! versions, Performance and graphics, Language and Transcription.
//!
//! The window holds a view of the saved settings. Every change applies at once
//! and goes to the app as an [`EditorRequest`], which saves it (the ribbon and
//! docking settings through [`EditorRequest::SaveLayout`], sent by the editor).

use crate::dialog::{self, Actions, Category, Dialog, Form, check_help, check_row, section};
use coursecraft_render::{Icon, PerformanceMode, ThemePref};
use egui::DragValue;

use crate::i18n::{self, I18N};
use crate::slide_size_dialog::{
    DEFAULT_SLIDE_SIZE, PRESETS, SLIDE_H_RANGE, SLIDE_W_RANGE, format_aspect_ratio,
    is_valid_slide_size,
};
use crate::{Editor, EditorRequest};

/// Autosave interval bounds in minutes. 0 turns autosave off.
pub const MAX_AUTOSAVE_MINUTES: u32 = 60;

/// Most file versions a project can keep. 0 turns versions off.
pub const MAX_VERSIONS_TO_KEEP: u32 = 100;

/// Which category of the Preferences window is showing. The window opens again on the last one
/// while the app runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PrefsTab {
    /// The author's name, new courses and updates.
    #[default]
    General,
    /// Colour theme, ribbon and docked panels.
    Appearance,
    /// Spelling, previews on hover and the text size unit.
    Editing,
    /// Autosave and earlier versions.
    Saving,
    /// Performance mode and graphics backend.
    Performance,
    /// Interface language.
    Language,
    /// Offline transcription models (desktop only).
    Transcription,
}

/// What the window shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrefsState {
    pub open: bool,
    /// The category showing.
    pub tab: PrefsTab,
    pub autosave_minutes: u32,
    /// How many earlier saves of a project to keep. 0 keeps none.
    pub versions_to_keep: u32,
    pub default_slide: (u32, u32),
    /// Underline misspellings while editing text.
    pub spell_check_as_you_type: bool,
    /// The author's display name, used as the reviewer name on replies
    /// written in the Comments panel.
    pub author_name: String,
    /// Editor performance profile preference.
    pub performance_mode: PerformanceMode,
    /// Check GitHub at most once a day on startup for a newer desktop version.
    pub auto_check_updates: bool,
    /// Preview gallery and picker choices live on the slide when hovering.
    pub preview_choices_on_hover: bool,
    /// Draw slide-flow arrows in the Scenes panel.
    pub flow_arrows: bool,
    pub show_off_slide_objects: bool,
    /// The unit font sizes are shown in.
    pub text_unit: crate::text_units::TextUnit,
    /// Graphics backend used the next time CourseCraft starts (desktop only).
    pub renderer: crate::renderer::RendererPref,
    /// Force offline speech models onto the CPU instead of automatic
    /// (Metal on macOS when it works).
    pub force_cpu_speech: bool,
}

impl Default for PrefsState {
    fn default() -> Self {
        Self {
            open: false,
            tab: PrefsTab::default(),
            autosave_minutes: 1,
            versions_to_keep: 10,
            default_slide: DEFAULT_SLIDE_SIZE,
            spell_check_as_you_type: true,
            author_name: String::new(),
            performance_mode: PerformanceMode::Auto,
            auto_check_updates: true,
            preview_choices_on_hover: true,
            flow_arrows: true,
            show_off_slide_objects: true,
            text_unit: crate::text_units::TextUnit::default(),
            renderer: crate::renderer::RendererPref::default(),
            force_cpu_speech: false,
        }
    }
}

impl Editor {
    /// Show the saved settings in the window.
    pub fn set_preferences(&mut self, autosave_minutes: u32, default_slide: (u32, u32)) {
        self.ui.prefs.autosave_minutes = autosave_minutes.min(MAX_AUTOSAVE_MINUTES);
        self.ui.prefs.default_slide = if is_valid_slide_size(default_slide.0, default_slide.1) {
            default_slide
        } else {
            DEFAULT_SLIDE_SIZE
        };
    }

    /// Show the saved number of versions to keep in the window.
    pub fn set_versions_to_keep(&mut self, versions: u32) {
        self.ui.prefs.versions_to_keep = versions.min(MAX_VERSIONS_TO_KEEP);
    }

    /// Set the active editor performance mode and immediately update editor cache ceilings.
    pub fn set_performance_mode(&mut self, mode: PerformanceMode) {
        self.performance_mode = mode;
        self.ui.prefs.performance_mode = mode;
        self.sync_perf_profile(None);
    }

    /// Show the saved automatic update check setting in the window.
    pub fn set_auto_check_updates(&mut self, enabled: bool) {
        self.ui.prefs.auto_check_updates = enabled;
    }

    /// Set the author's display name for comment replies (the app shell
    /// passes the saved value at start-up, like the other preferences).
    pub fn set_author_name(&mut self, name: &str) {
        self.ui.prefs.author_name = name.trim().chars().take(512).collect::<String>();
    }

    /// Show the saved force-CPU-for-speech-models setting in the window.
    pub fn set_force_cpu_speech(&mut self, force_cpu: bool) {
        self.ui.prefs.force_cpu_speech = force_cpu;
    }

    /// Open the Preferences window.
    pub fn open_preferences(&mut self) {
        self.ui.prefs.open = true;
    }

    /// Open Preferences › Transcription (offline model manager).
    pub fn open_transcription_preferences(&mut self) {
        self.ui.prefs.open = true;
        self.ui.prefs.tab = PrefsTab::Transcription;
        if self.transcription_available && !self.transcription.checked {
            self.transcription.checked = true;
            self.pending_requests
                .push(EditorRequest::TranscribeCheckModels);
        }
    }
}

/// Show the window when open.
pub fn show_preferences_window(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.ui.prefs.open {
        return;
    }
    let mut open = true;
    let mut close = false;
    let before = editor.ui.prefs.clone();
    let mut theme = editor.theme_pref;
    let updates_available = editor.updates_available;
    let mut auto_check = editor.ui.prefs.auto_check_updates;
    let mut preview_on_hover = editor.ui.prefs.preview_choices_on_hover;
    let mut text_unit = editor.ui.prefs.text_unit;
    let mut renderer = editor.ui.prefs.renderer;
    let can_pick_renderer = editor.automation_available && !cfg!(target_arch = "wasm32");
    let mut language = editor.language.clone();
    let transcription_available = editor.transcription_available && !cfg!(target_arch = "wasm32");
    let mut prefs_tab = editor.ui.prefs.tab;
    let mut transcription_requests: Vec<EditorRequest> = Vec::new();
    let mut categories = vec![
        Category::new(PrefsTab::General, Icon::Gear, tl!("General")),
        Category::new(PrefsTab::Appearance, Icon::Palette, tl!("Appearance")),
        Category::new(PrefsTab::Editing, Icon::PencilSimple, tl!("Editing")),
        Category::new(
            PrefsTab::Saving,
            Icon::FloppyDisk,
            tl!("Saving and versions"),
        ),
        Category::new(
            PrefsTab::Performance,
            Icon::Lightning,
            tl!("Speed and graphics"),
        ),
        Category::new(PrefsTab::Language, Icon::TextAa, tl!("Language")),
    ];
    if transcription_available {
        categories.push(Category::new(
            PrefsTab::Transcription,
            Icon::Subtitles,
            tl!("Transcription"),
        ));
    } else if prefs_tab == PrefsTab::Transcription {
        prefs_tab = PrefsTab::General;
    }
    // Keyed by the English title, so the window keeps its place when the language changes.
    Dialog::new(tl!("Preferences"), egui::Id::unique(("coursecraft_dialog", "Preferences")))
        .open(&mut open)
        .width(dialog::DIALOG_LARGE)
        .height(dialog::DIALOG_LARGE_HEIGHT)
        .show_with_footer(ctx, |dialog| {
            dialog.categories(&mut prefs_tab, &categories, |dialog, tab| {
                dialog.body(|ui| {
                    // One label column for the whole window, so the fields do not move when
                    // the category changes.
                    let form = Form::new(
                        ui,
                        &[
                            tl!("Your name"),
                            tl!("Slide size"),
                            tl!("Width and height"),
                            tl!("Theme"),
                            tl!("Text size unit"),
                            tl!("Autosave every"),
                            tl!("Versions to keep"),
                            tl!("Performance"),
                            tl!("Graphics"),
                            tl!("Interface language"),
                        ],
                    );
                    let ui_state = &mut editor.ui;
                    match tab {
                        PrefsTab::General => {
                            let prefs = &mut ui_state.prefs;
                            section(ui, tl!("You"));
                            form.row(ui, tl!("Your name"), |ui, _| {
                                crate::widgets::text_field(
                                    ui,
                                    egui::TextEdit::singleline(&mut prefs.author_name)
                                        .align(crate::i18n::text_edit_align())
                                        .id(egui::Id::unique("prefs_author_name"))
                                        .hint_text(tl!("Your name"))
                                        .desired_width(FIELD_WIDTH),
                                );
                            });
                            form.help(
                                ui,
                                tl!("Used as your name on replies in the Comments panel."),
                            );
                            section(ui, tl!("New courses"));
                            default_slide_size(ui, form, &mut prefs.default_slide);
                            if updates_available {
                                section(ui, tl!("Updates"));
                                check_row(
                                    ui,
                                    &mut auto_check,
                                    tl!("Check for updates automatically"),
                                );
                                check_help(
                                    ui,
                                    tl!(
                                        "Checks GitHub each time CourseCraft starts. No personal data is sent."
                                    ),
                                );
                            }
                        }
                        PrefsTab::Appearance => {
                            section(ui, tl!("Colours"));
                            form.row(ui, tl!("Theme"), |ui, _| {
                                for (pref, label) in [
                                    (ThemePref::System, "System"),
                                    (ThemePref::Light, "Light"),
                                    (ThemePref::Dark, "Dark"),
                                ] {
                                    let loc = if label == "Light" {
                                        crate::tc!("theme", "Light")
                                    } else {
                                        tl!(label)
                                    };
                                    if crate::widgets::radio(ui, theme == pref, loc).clicked() {
                                        theme = pref;
                                    }
                                }
                            });
                            section(ui, tl!("Window layout"));
                            check_row(ui, &mut ui_state.ribbon.visible, tl!("Ribbon"));
                            check_help(
                                ui,
                                tl!("Commands in tabs above the slide. Off shows the older toolbar."),
                            );
                            check_row(ui, &mut ui_state.dock.enabled, tl!("Docked panels"));
                            check_help(
                                ui,
                                tl!("Move, tab, float and close the panels. Off keeps them fixed."),
                            );
                        }
                        PrefsTab::Editing => {
                            section(ui, tl!("Writing"));
                            check_row(
                                ui,
                                &mut ui_state.prefs.spell_check_as_you_type,
                                tl!("Check spelling as you type"),
                            );
                            form.row(ui, tl!("Text size unit"), |ui, _| {
                                for (unit, label) in [
                                    (crate::text_units::TextUnit::Points, "Points"),
                                    (crate::text_units::TextUnit::Pixels, "Pixels"),
                                ] {
                                    if crate::widgets::radio(ui, text_unit == unit, tl!(label))
                                        .clicked()
                                    {
                                        text_unit = unit;
                                    }
                                }
                            });
                            section(ui, tl!("On the slide"));
                            check_row(ui, &mut preview_on_hover, tl!("Preview choices on hover"));
                            check_help(
                                ui,
                                tl!(
                                    "Shows a style, font or theme on the slide while the pointer is over it."
                                ),
                            );
                        }
                        PrefsTab::Saving => {
                            let prefs = &mut ui_state.prefs;
                            section(ui, tl!("Autosave"));
                            form.row(ui, tl!("Autosave every"), |ui, _| {
                                let autosave_unit = tl!("{n} min");
                                ui.add(
                                    DragValue::new(&mut prefs.autosave_minutes)
                                        .range(0..=MAX_AUTOSAVE_MINUTES)
                                        .custom_formatter(move |n, _| {
                                            let val = n.round().max(0.0) as u32;
                                            craft_i18n::fmt(
                                                autosave_unit,
                                                &[("n", &val.to_string())],
                                            )
                                        })
                                        .custom_parser(|s| {
                                            s.chars()
                                                .filter(|c| c.is_ascii_digit())
                                                .collect::<String>()
                                                .parse::<f64>()
                                                .ok()
                                        }),
                                );
                            });
                            form.help(ui, tl!("0 turns autosave off."));
                            section(ui, tl!("Earlier versions"));
                            form.row(ui, tl!("Versions to keep"), |ui, _| {
                                let versions_unit = tl!("{n} per file");
                                ui.add(
                                    DragValue::new(&mut prefs.versions_to_keep)
                                        .range(0..=MAX_VERSIONS_TO_KEEP)
                                        .custom_formatter(move |n, _| {
                                            let val = n.round().max(0.0) as u32;
                                            craft_i18n::fmt(
                                                versions_unit,
                                                &[("n", &val.to_string())],
                                            )
                                        })
                                        .custom_parser(|s| {
                                            s.chars()
                                                .filter(|c| c.is_ascii_digit())
                                                .collect::<String>()
                                                .parse::<f64>()
                                                .ok()
                                        }),
                                );
                            });
                            form.help(
                                ui,
                                tl!("Each save keeps the file it replaced. 0 turns versions off."),
                            );
                        }
                        PrefsTab::Performance => {
                            let prefs = &mut ui_state.prefs;
                            section(ui, tl!("Speed"));
                            form.row(ui, tl!("Performance"), |ui, _| {
                                for (mode, label) in [
                                    (PerformanceMode::Auto, "Automatic"),
                                    (PerformanceMode::Standard, "Standard"),
                                    (PerformanceMode::Lite, "Lite"),
                                ] {
                                    if crate::widgets::radio(
                                        ui,
                                        prefs.performance_mode == mode,
                                        tl!(label),
                                    )
                                    .clicked()
                                    {
                                        prefs.performance_mode = mode;
                                    }
                                }
                            });
                            form.help(
                                ui,
                                tl!(
                                    "Lite lowers editor cache sizes and preview detail on older hardware. Published courses are not affected."
                                ),
                            );
                            if can_pick_renderer {
                                section(ui, tl!("Drawing"));
                                form.row(ui, tl!("Graphics"), |ui, _| {
                                    for choice in crate::renderer::RendererPref::offered() {
                                        if crate::widgets::radio(
                                            ui,
                                            renderer == choice,
                                            tl!(choice.label()),
                                        )
                                        .clicked()
                                        {
                                            renderer = choice;
                                        }
                                    }
                                });
                                form.help(
                                    ui,
                                    tl!(
                                        "Takes effect the next time CourseCraft starts. Try OpenGL if the window flickers."
                                    ),
                                );
                            }
                        }
                        PrefsTab::Language => {
                            section(ui, tl!("Language"));
                            language_picker(ui, form, &mut language);
                        }
                        PrefsTab::Transcription => {
                            crate::transcription::show_transcription_settings(
                                editor,
                                ui,
                                &mut transcription_requests,
                            );
                        }
                    }
                });
            });
            if dialog.actions(Actions::close()).is_some() {
                close = true;
            }
        });
    requests.extend(transcription_requests);
    editor.ui.prefs.tab = prefs_tab;
    if language != editor.language {
        let next = crate::i18n::normalize(&language);
        let next_code = crate::i18n::I18N.code(crate::i18n::resolve(&next));
        if crate::i18n::is_catalog_loaded(next_code) {
            editor.set_language(&next);
        }
        requests.push(EditorRequest::SetLanguage(next));
    }
    if theme != editor.theme_pref {
        editor.theme_pref = theme;
        requests.push(EditorRequest::SetTheme(theme));
    }
    let mut before_cmp = before.clone();
    before_cmp.tab = editor.ui.prefs.tab;
    // The Transcription tab owns this one and reports it through
    // `SetForceCpuSpeech`, not the general preferences save.
    before_cmp.force_cpu_speech = editor.ui.prefs.force_cpu_speech;
    // Your name reports through `SetAuthorName` below, not the general save.
    before_cmp
        .author_name
        .clone_from(&editor.ui.prefs.author_name);
    if editor.ui.prefs != before_cmp {
        if editor.ui.prefs.performance_mode != editor.performance_mode {
            editor.performance_mode = editor.ui.prefs.performance_mode;
            editor.sync_perf_profile(Some(ctx));
        }
        requests.push(EditorRequest::SetPreferences {
            autosave_minutes: editor.ui.prefs.autosave_minutes,
            versions_to_keep: editor.ui.prefs.versions_to_keep,
            default_slide: editor.ui.prefs.default_slide,
            spell_check_as_you_type: editor.ui.prefs.spell_check_as_you_type,
            spell_words: editor.ui.spell_words.clone(),
            performance_mode: editor.ui.prefs.performance_mode,
        });
    }
    if editor.ui.prefs.author_name != before.author_name {
        requests.push(EditorRequest::SetAuthorName(
            editor
                .ui
                .prefs
                .author_name
                .trim()
                .chars()
                .take(512)
                .collect(),
        ));
    }
    if auto_check != editor.ui.prefs.auto_check_updates {
        editor.ui.prefs.auto_check_updates = auto_check;
        requests.push(EditorRequest::SetAutoCheckUpdates(auto_check));
    }
    if preview_on_hover != editor.ui.prefs.preview_choices_on_hover {
        editor.set_preview_choices_on_hover(preview_on_hover);
        requests.push(EditorRequest::SetPreviewOnHover(preview_on_hover));
    }
    if text_unit != editor.ui.prefs.text_unit {
        editor.set_text_unit(text_unit);
        requests.push(EditorRequest::SetTextUnit(text_unit));
    }
    if renderer != editor.ui.prefs.renderer {
        editor.set_renderer(renderer);
        requests.push(EditorRequest::SetRenderer(renderer));
    }
    if !open || close {
        editor.ui.prefs.open = false;
        editor.transcription.confirm_remove = None;
    }
}

/// Rich text for a language's own name, using its dedicated preview font when
/// loaded (so Japanese, Chinese and Korean names draw cleanly before switching).
pub(crate) fn language_name_text(ctx: &egui::Context, lang: i18n::Lang) -> egui::RichText {
    let name = I18N.name(lang);
    let code = I18N.code(lang);
    let mut text = egui::RichText::new(name);
    if let Some(family) = coursecraft_render::picker_font_family(ctx, code) {
        text = text.family(family);
    }
    text
}

/// Shared menu items for choosing "Automatic (system)" or an offered language.
/// Loads preview fonts for Japanese, Chinese and Korean while open.
pub(crate) fn language_menu_items(ui: &mut egui::Ui, setting: &mut String) -> bool {
    let _ = coursecraft_render::install_ui_picker_fonts(ui.ctx());
    let mut changed = false;
    let auto = tl!("Automatic (system)");
    if ui
        .selectable_label(setting.eq_ignore_ascii_case(i18n::AUTO), auto)
        .clicked()
    {
        *setting = i18n::AUTO.to_owned();
        changed = true;
    }
    let languages = i18n::picker_languages();
    for lang in &languages {
        let code = I18N.code(*lang);
        let label = language_name_text(ui.ctx(), *lang);
        if ui
            .selectable_label(setting.eq_ignore_ascii_case(code), label)
            .clicked()
        {
            *setting = code.to_owned();
            changed = true;
        }
    }
    changed
}

/// Width of a text or pick-list field in Preferences.
const FIELD_WIDTH: f32 = 260.0;

/// Preferences › General: the slide size a new course starts with, as a preset and as numbers.
fn default_slide_size(ui: &mut egui::Ui, form: Form, size: &mut (u32, u32)) {
    let custom_mode_id = egui::Id::unique("prefs_custom_slide_size_mode");
    let mut custom_mode = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(custom_mode_id))
        .unwrap_or(false);
    let selected_preset = if custom_mode {
        None
    } else {
        PRESETS.iter().find(|p| (p.w, p.h) == *size)
    };
    let selected_label = selected_preset.map_or(tl!("Custom"), |p| tl!(p.label));
    form.row(ui, tl!("Slide size"), |ui, _| {
        crate::widgets::styled_combo(ui, "prefs_default_slide_combo", FIELD_WIDTH)
            .selected_text(selected_label)
            .show_ui(ui, |ui| {
                for preset in PRESETS {
                    if ui
                        .selectable_label(
                            !custom_mode && *size == (preset.w, preset.h),
                            tl!(preset.label),
                        )
                        .clicked()
                    {
                        *size = (preset.w, preset.h);
                        custom_mode = false;
                    }
                }
                let is_custom = selected_preset.is_none();
                if ui.selectable_label(is_custom, tl!("Custom")).clicked() {
                    custom_mode = true;
                }
            });
    });
    ui.ctx()
        .data_mut(|d| d.insert_temp(custom_mode_id, custom_mode));
    form.row(ui, tl!("Width and height"), |ui, _| {
        ui.add(
            DragValue::new(&mut size.0)
                .range(SLIDE_W_RANGE)
                .suffix(" px"),
        );
        ui.label("×");
        ui.add(
            DragValue::new(&mut size.1)
                .range(SLIDE_H_RANGE)
                .suffix(" px"),
        );
        ui.small(format_aspect_ratio(size.0, size.1));
    });
}
/// Preferences › Language: Automatic (the system language) or one language the
/// build offers, each named in itself.
fn language_picker(ui: &mut egui::Ui, form: Form, setting: &mut String) {
    let languages = i18n::picker_languages();
    let auto = tl!("Automatic (system)");
    let selected = if setting.eq_ignore_ascii_case(i18n::AUTO) {
        egui::RichText::new(auto)
    } else {
        I18N.from_code(setting).map_or_else(
            || egui::RichText::new(setting.as_str()),
            |lang| language_name_text(ui.ctx(), lang),
        )
    };
    let active = i18n::resolve(setting);
    let active_code = I18N.code(active).to_owned();
    form.row(ui, tl!("Interface language"), |ui, _| {
        ui.horizontal_wrapped(|ui| {
            crate::widgets::styled_combo(ui, "preferences_language", FIELD_WIDTH)
                .height(320.0)
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    let _ = language_menu_items(ui, setting);
                });
            // Show a bilingual notice beside the picker when a CJK language lacks a font.
            if i18n::needs_cjk_font(&active_code) {
                let status = coursecraft_render::ui_locale_font_status(ui.ctx(), &active_code);
                if status == coursecraft_render::UiLocaleFontStatus::Missing
                    && let Some(notice) = i18n::missing_cjk_font_notice(&active_code)
                {
                    ui.label(
                        egui::RichText::new(notice)
                            .small()
                            .color(coursecraft_render::palette(ui.ctx()).warning),
                    );
                }
            }
        });
    });
    if active != i18n::Lang::EN {
        form.row(ui, "", |ui, _| {
            let url = crate::project_links::translating_url();
            let label = tl!("Improve this translation");
            let tip = tl!("Open the translation guide on GitHub");
            let link = ui.add(egui::Link::new(egui::RichText::new(label).small()));
            link.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Link,
                    ui.is_enabled(),
                    tl!("Improve this translation, opens on GitHub"),
                )
            });
            if link.on_hover_text(tip).clicked() {
                crate::report::open_link(ui.ctx(), &url);
            }
        });
    }
    if languages.len() <= 1 {
        form.help(
            ui,
            tl!("This build has no translations yet, so the interface is in English."),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_harness::TestHarness;
    use coursecraft_course::Course;

    fn sample_course() -> Course {
        let json = include_str!("../../../examples/hello-course/course.json");
        Course::from_json(json).expect("hello-course fixture")
    }

    /// UI-05: Toggling "Check for updates automatically" emits `SetAutoCheckUpdates`
    /// without spuriously emitting `SetPreferences`.
    #[test]
    fn ui05_preferences_auto_check_toggle() {
        // Tall enough that the scrolled dialog body shows the updates checkbox
        // below the Text size unit row.
        let mut h = TestHarness::new_with_size(sample_course(), (1280.0, 1200.0));
        h.editor.set_updates_available(true);
        assert!(h.editor.ui.prefs.auto_check_updates);

        h.editor.open_preferences();
        h.idle_frame();
        h.idle_frame();

        let toggle_pos = h
            .find_text("Check for updates automatically")
            .expect("auto-check updates checkbox");
        let reqs = h.click_at_requests(toggle_pos);
        assert!(!h.editor.ui.prefs.auto_check_updates);
        assert!(
            reqs.contains(&EditorRequest::SetAutoCheckUpdates(false)),
            "expected SetAutoCheckUpdates(false), got {reqs:?}"
        );
        assert!(
            !reqs
                .iter()
                .any(|r| matches!(r, EditorRequest::SetPreferences { .. })),
            "toggling auto_check_updates must not emit SetPreferences, got {reqs:?}"
        );

        let toggle_pos = h
            .find_text("Check for updates automatically")
            .expect("auto-check updates checkbox");
        let reqs = h.click_at_requests(toggle_pos);
        assert!(h.editor.ui.prefs.auto_check_updates);
        assert!(
            reqs.contains(&EditorRequest::SetAutoCheckUpdates(true)),
            "expected SetAutoCheckUpdates(true), got {reqs:?}"
        );
        assert!(
            !reqs
                .iter()
                .any(|r| matches!(r, EditorRequest::SetPreferences { .. })),
            "toggling auto_check_updates must not emit SetPreferences, got {reqs:?}"
        );
    }

    /// Preferences › Graphics: picking OpenGL emits `SetRenderer`, and the group is
    /// not drawn without the desktop host.
    #[test]
    fn graphics_renderer_choice_emits_set_renderer() {
        let mut h = TestHarness::new_with_size(sample_course(), (1280.0, 1400.0));
        h.editor.set_automation_available(true);
        h.editor.open_preferences();
        h.editor.ui.prefs.tab = PrefsTab::Performance;
        h.idle_frame();
        h.idle_frame();
        assert!(h.find_text("Graphics").is_some());
        let pos = h.find_text("OpenGL").expect("OpenGL radio");
        let reqs = h.click_at_requests(pos);
        assert!(
            reqs.contains(&EditorRequest::SetRenderer(
                crate::renderer::RendererPref::OpenGl
            )),
            "got {reqs:?}"
        );
        assert_eq!(
            h.editor.ui.prefs.renderer,
            crate::renderer::RendererPref::OpenGl
        );
    }

    /// M107 s4: the "Use CPU for speech models" checkbox on
    /// Preferences › Transcription emits `SetForceCpuSpeech` and flips the
    /// saved view state, without emitting `SetPreferences`.
    #[test]
    fn m107_s4_force_cpu_speech_checkbox_emits_request() {
        let mut h = TestHarness::new_with_size(sample_course(), (1280.0, 1200.0));
        h.editor.set_transcription_available(true);
        assert!(!h.editor.ui.prefs.force_cpu_speech);

        h.editor.open_transcription_preferences();
        h.idle_frame();
        h.idle_frame();

        let toggle_pos = h
            .find_text("Use CPU for speech models")
            .expect("force-CPU checkbox");
        let reqs = h.click_at_requests(toggle_pos);
        assert!(h.editor.ui.prefs.force_cpu_speech);
        assert!(
            reqs.contains(&EditorRequest::SetForceCpuSpeech(true)),
            "expected SetForceCpuSpeech(true), got {reqs:?}"
        );
        assert!(
            !reqs
                .iter()
                .any(|r| matches!(r, EditorRequest::SetPreferences { .. })),
            "toggling force-CPU must not emit SetPreferences, got {reqs:?}"
        );
    }

    #[test]
    fn graphics_group_is_hidden_without_the_desktop_host() {
        let mut h = TestHarness::new_with_size(sample_course(), (1280.0, 1400.0));
        h.editor.open_preferences();
        h.editor.ui.prefs.tab = PrefsTab::Performance;
        h.idle_frame();
        h.idle_frame();
        assert!(h.find_text("Standard").is_some());
        assert!(h.find_text("OpenGL").is_none());
    }
}
