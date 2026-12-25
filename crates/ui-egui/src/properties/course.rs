//! Properties › Course (`docs/ui/panels.md` › Course tab): the course, its theme
//! and its player, one section per former Player Properties tab. The rows are the
//! Course settings window's, shared through `course_settings` and `theme_dialog`,
//! so both apply the same engine commands.

use super::{SectionRows, inspector_row, show_section};
use crate::Editor;
use crate::course_settings::{
    CourseSettingsOutcome, apply_course_settings_outcome, bool_variable_names,
    course_settings_form, show_captions_rows, show_course_id_language_rows,
    show_cover_and_media_rows, show_labels_grid_rows, show_labels_tab, show_layout_tab,
    show_menu_access_row, show_menu_slides, show_next_unlocks_row, show_player_bar_toggles,
    show_player_chrome_rows, show_player_extra_toggles, show_player_preset_buttons, show_quiz_tab,
    show_seekbar_row, show_tracking_tab,
};
use crate::dock::Panel;
use crate::panels::Section;
use crate::properties::PropertiesTab;
use crate::resources_ui::ResourceActions;
use crate::theme_dialog::{ThemeEdits, finish_theme_section, show_theme_section};
use egui::{TextEdit, Ui};
use serde_json::Value as Json;

impl Editor {
    /// Home › Player and the Publish dialog's Player link: Properties › Course ›
    /// Player features, with its More… open.
    pub fn open_player_features(&mut self) {
        crate::panels::open_at(self, Panel::Properties, Some(Section::CoursePlayerFeatures));
    }
}

/// Whether the Course tab is on screen (its Theme rows may ask to reset the theme).
/// With docking off, the fixed Properties panel is hidden while the right edge is
/// collapsed to its rail.
pub(crate) fn course_tab_shown(editor: &Editor) -> bool {
    let properties_shown = if editor.ui.dock.enabled {
        editor.ui.dock.rect(Panel::Properties).is_some()
    } else {
        !editor.ui.dock.collapsed.right
    };
    editor.ui.properties_tab == PropertiesTab::Course && properties_shown
}

pub(super) fn show_course_tab(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    editor
        .ui
        .course_settings
        .sync(&editor.session.course, editor.session.revision);
    editor
        .ui
        .theme_dialog
        .sync(&editor.session.course, editor.session.revision);
    let form = course_settings_form(ui);
    let bool_names = bool_variable_names(&editor.session.course);
    let needs_result = !editor.session.course.reports_result();
    let mut outcome = CourseSettingsOutcome::default();
    let mut theme = ThemeEdits::default();

    show_section(
        editor,
        ui,
        Section::CourseGeneral,
        true,
        |editor, ui, rows| match rows {
            SectionRows::Common => show_course_general_rows(editor, ui, actions_to_run),
            SectionRows::More => {
                show_course_id_language_rows(editor, ui, &form, &mut outcome);
                show_cover_and_media_rows(
                    editor,
                    ui,
                    &form,
                    tl!("Cover image"),
                    &mut outcome,
                    false,
                );
            }
        },
    );
    show_section(
        editor,
        ui,
        Section::CourseTheme,
        true,
        |editor, ui, rows| {
            show_theme_section(editor, ui, rows, &mut theme);
        },
    );
    show_section(
        editor,
        ui,
        Section::CoursePlayerFeatures,
        true,
        |editor, ui, rows| match rows {
            SectionRows::Common => {
                let width = ui.available_width();
                crate::player_preview::show_live_preview(
                    ui,
                    &editor.session.course,
                    &mut editor.ui.player_preview,
                    width,
                );
                ui.add_space(coursecraft_render::SPACE_SM);
                show_layout_tab(editor, ui, true, &mut outcome);
                ui.add_space(coursecraft_render::SPACE_SM);
                show_player_bar_toggles(editor, ui, &mut outcome);
            }
            SectionRows::More => {
                show_player_extra_toggles(editor, ui, &form, &mut outcome);
                show_seekbar_row(editor, ui, &form, &mut outcome);
                show_next_unlocks_row(editor, ui, &form, &bool_names, &mut outcome);
                ui.add_space(coursecraft_render::SPACE_SM);
                show_player_preset_buttons(ui, &mut outcome);
            }
        },
    );
    show_section(
        editor,
        ui,
        Section::CourseMenu,
        true,
        |editor, ui, rows| match rows {
            SectionRows::Common => show_menu_access_row(editor, ui, &form, &mut outcome),
            SectionRows::More => show_menu_slides(editor, ui, &mut outcome),
        },
    );
    // Resources and Glossary are one list each: no More….
    show_section(
        editor,
        ui,
        Section::CourseResources,
        false,
        |editor, ui, _| {
            let actions = editor.ui.course_settings.resources.show_resources(ui);
            merge_resource_actions(&mut outcome.resource_actions, actions);
        },
    );
    show_section(
        editor,
        ui,
        Section::CourseGlossary,
        false,
        |editor, ui, _| {
            let actions = editor.ui.course_settings.resources.show_glossary(ui);
            merge_resource_actions(&mut outcome.resource_actions, actions);
        },
    );
    show_section(
        editor,
        ui,
        Section::CoursePlayerColours,
        true,
        |editor, ui, rows| match rows {
            SectionRows::Common => show_player_chrome_rows(editor, ui, &mut outcome),
            SectionRows::More => {
                ui.add_space(coursecraft_render::SPACE_SM);
                show_captions_rows(editor, ui, &form, &mut outcome);
            }
        },
    );
    show_section(
        editor,
        ui,
        Section::CourseLabels,
        true,
        |editor, ui, rows| match rows {
            SectionRows::Common => {
                let (reset_all, updates) = show_labels_tab(
                    ui,
                    &editor.session.course,
                    &mut editor.ui.course_settings,
                    None,
                    false,
                );
                outcome.reset_all_strings |= reset_all;
                outcome.pending_string_updates.extend(updates);
                // The grid this search filters sits under More…: a search
                // with nothing to search yet would look broken, so open it.
                if !editor.ui.course_settings.label_search.trim().is_empty() {
                    editor
                        .ui
                        .panels
                        .sections
                        .set_more_open(Section::CourseLabels, true);
                }
            }
            SectionRows::More => {
                let updates = show_labels_grid_rows(
                    ui,
                    &editor.session.course,
                    &mut editor.ui.course_settings,
                );
                outcome.pending_string_updates.extend(updates);
            }
        },
    );
    show_section(
        editor,
        ui,
        Section::CourseQuiz,
        true,
        |editor, ui, rows| match rows {
            SectionRows::Common => {
                show_quiz_tab(editor, ui, &form, &mut outcome);
                // The summary stands in for the tracking rows while More… is closed.
                if !editor.ui.panels.sections.is_more_open(Section::CourseQuiz) {
                    inspector_row(ui, "Tracking", |ui| {
                        ui.add(
                            egui::Label::new(crate::tracking_ui::tracking_summary(
                                &editor.session.course,
                            ))
                            .wrap(),
                        );
                    });
                }
            }
            SectionRows::More => {
                ui.add_space(coursecraft_render::SPACE_SM);
                show_tracking_tab(
                    editor,
                    ui,
                    needs_result,
                    "course_tab_tracking",
                    &mut outcome,
                );
            }
        },
    );

    finish_theme_section(editor, &ui.ctx().clone(), theme);
    apply_course_settings_outcome(editor, outcome);
}

fn merge_resource_actions(into: &mut ResourceActions, from: ResourceActions) {
    into.runs.extend(from.runs);
    if from.pick_file.is_some() {
        into.pick_file = from.pick_file;
    }
}

/// The General section's common rows: title, slide count and slide size.
fn show_course_general_rows(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let title = editor.session.course.title.clone();
    let slide_count = editor.session.course.slides().count();

    inspector_row(ui, "Title", |ui| {
        let rem_w = ui.available_width().max(30.0);
        let r = crate::widgets::text_field_sized(
            ui,
            [rem_w, coursecraft_render::CONTROL_COMPACT],
            TextEdit::singleline(&mut editor.ui.properties.course_title)
                .align(egui::Align2::LEFT_CENTER)
                .id_salt("course_inspector_title"),
        );
        let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (r.lost_focus() || enter) && editor.ui.properties.course_title.trim() != title.as_str() {
            actions_to_run.push((
                "course.update",
                serde_json::json!({ "title": editor.ui.properties.course_title.trim() }),
            ));
        }
    });
    inspector_row(ui, "Slides", |ui| {
        let count_u64 = u64::try_from(slide_count).unwrap_or(u64::MAX);
        ui.label(crate::i18n::I18N.trn(
            crate::i18n::current(),
            count_u64,
            "{n} slide",
            "{n} slides",
        ));
    });
    let slide_size = editor.session.course.slide_size;
    let ratio = crate::slide_size_dialog::format_aspect_ratio(slide_size.w, slide_size.h);
    inspector_row(ui, "Slide size", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} × {} px ({ratio})", slide_size.w, slide_size.h));
            if ui.button(tl!("Change…")).clicked() {
                editor.open_slide_size_dialog();
            }
        });
    });
}
