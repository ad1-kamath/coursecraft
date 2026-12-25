//! File > Version History: a list of earlier saves of the open project, each
//! opened as a copy or deleted. The app owns the files; this window only shows
//! the rows it is given and asks for an action through an [`EditorRequest`].

use crate::dialog::Dialog;
use egui::{Button, Grid};

use crate::{Editor, EditorRequest};
use coursecraft_render::design;

/// One earlier save of the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRow {
    /// Names the version to the app. Not shown.
    pub id: String,
    /// Date and time, such as `2026-11-11 15:30:45 UTC`.
    pub when: String,
    /// Size, such as `1.2 MB`.
    pub size: String,
    /// Slide count, or `None` when the version cannot be read.
    pub slides: Option<usize>,
}

/// What the window shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VersionHistoryState {
    pub open: bool,
    /// Whether the project has a file on disk. Without one there is no history.
    pub has_file: bool,
    /// The project is a folder kept in git, which is its own history. No
    /// versions are kept for it, and the window says so.
    pub folder_project: bool,
    /// Newest first.
    pub rows: Vec<VersionRow>,
    /// The version whose Delete was clicked, waiting for the person to confirm.
    pub confirm_delete: Option<VersionRow>,
}

impl Editor {
    /// Tell the editor whether the open project has a file on disk, which
    /// enables File > Version History.
    pub fn set_project_has_file(&mut self, has_file: bool) {
        self.ui.versions.has_file = has_file;
    }

    /// Tell the editor the open project is a folder for git, so the Version
    /// History window explains that git is the history.
    pub fn set_project_is_folder(&mut self, folder: bool) {
        self.ui.versions.folder_project = folder;
    }

    /// Show the window with these rows, newest first.
    pub fn show_version_history(&mut self, rows: Vec<VersionRow>) {
        self.ui.versions.rows = rows;
        self.ui.versions.open = true;
    }

    /// Replace the rows of an open window, after a delete.
    pub fn set_version_rows(&mut self, rows: Vec<VersionRow>) {
        self.ui.versions.rows = rows;
    }
}

/// Show the window when open.
pub fn show_version_history_window(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.ui.versions.open {
        return;
    }
    let mut open = true;
    let mut close = false;
    let has_confirm = editor.ui.versions.confirm_delete.is_some();
    Dialog::new(crate::tl!("Version history"))
        .id(egui::Id::unique(("coursecraft_dialog", "Version history")))
        .open(&mut open)
        .close_on_escape(!has_confirm)
        .resizable(true)
        .default_size(egui::vec2(540.0, 380.0))
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                if editor.ui.versions.folder_project {
                    ui.label(crate::tl!(
                        "This project is a folder, so git is its history. CourseCraft keeps no versions of it. Use git to see or restore earlier states."
                    ));
                    return;
                }
                let rows = editor.ui.versions.rows.clone();
                if rows.is_empty() {
                    ui.label(crate::tl!(
                        "No earlier versions yet. A version is kept each time you save over an existing file."
                    ));
                    return;
                }
                ui.label(design::caption(crate::tl!(
                    "Each save keeps the file it replaced. Open as copy never changes your project."
                )));
                ui.add_space(design::SPACE_MD);
                Grid::new("version_history_rows")
                    .num_columns(4)
                    .spacing([design::SPACE_XL, design::SPACE_MD])
                    .show(ui, |ui| {
                        for row in &rows {
                            ui.label(&row.when);
                            ui.label(&row.size);
                            match row.slides {
                                Some(n) => ui.label(crate::i18n::I18N.trn(
                                    crate::i18n::current(),
                                    u64::try_from(n).unwrap_or(u64::MAX),
                                    "{n} slide",
                                    "{n} slides",
                                )),
                                None => ui.colored_label(
                                    ui.visuals().error_fg_color,
                                    crate::tl!("Damaged"),
                                ),
                            };
                            ui.horizontal(|ui| {
                                if row.slides.is_some()
                                    && ui
                                        .add(Button::new(crate::tl!("Open as copy")))
                                        .on_hover_text(crate::i18n::translate_with(
                                            "Open the version from {when} as a new copy",
                                            &[("when", &crate::i18n::ltr(&row.when))],
                                        ))
                                        .clicked()
                                {
                                    requests
                                        .push(EditorRequest::OpenVersionCopy { id: row.id.clone() });
                                }
                                if crate::destructive_action_button(ui, crate::tl!("Delete"))
                                    .on_hover_text(crate::i18n::translate_with(
                                        "Delete the version from {when}",
                                        &[("when", &crate::i18n::ltr(&row.when))],
                                    ))
                                    .clicked()
                                {
                                    editor.ui.versions.confirm_delete = Some(row.clone());
                                }
                            });
                            ui.end_row();
                        }
                    });
            });
            dialog.footer(|ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::primary_button(ui, crate::tl!("Close")).clicked() {
                            close = true;
                        }
                    });
                });
            });
        });
    if !open || close {
        editor.ui.versions.open = false;
        editor.ui.versions.confirm_delete = None;
        return;
    }
    show_delete_confirm(editor, ctx, requests);
}

/// Ask before a version is deleted: a deleted version cannot be restored.
fn show_delete_confirm(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    let Some(row) = editor.ui.versions.confirm_delete.clone() else {
        return;
    };
    let mut open = true;
    let mut confirmed = false;
    let mut cancel = false;
    Dialog::new(crate::tl!("Delete version"))
        .id(egui::Id::unique("version_history_delete_confirm"))
        .open(&mut open)
        .width(340.0)
        .show(ctx, |ui| {
            ui.label(crate::tl!(
                "Delete this version? It is removed from the version history and cannot be restored."
            ));
            ui.label(design::caption(&row.when));
            ui.add_space(design::SPACE_MD);
            ui.horizontal(|ui| {
                if crate::destructive_action_button(ui, crate::tl!("Delete")).clicked() {
                    confirmed = true;
                }
                if ui.button(crate::tl!("Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
    if confirmed {
        requests.push(EditorRequest::DeleteVersion { id: row.id });
    }
    if confirmed || cancel || !open {
        editor.ui.versions.confirm_delete = None;
    }
}
