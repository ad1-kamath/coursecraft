//! Insert ▸ Web object dialog and placement.
//!
//! A web object is either an `https://` address or a folder of files copied
//! into the project's media. Folder picking belongs to the host shell, so the
//! dialog asks for it through [`EditorRequest::PickWebFolder`].

use crate::dialog::{Action, Actions, Dialog, Form, help, section};
use coursecraft_course::{ObjectKind, Rect, WebSource};
use egui::TextEdit;

use crate::{Editor, EditorRequest};

/// The frame a new web object gets: 60% of the slide, centred.
#[must_use]
pub fn web_frame(editor: &Editor) -> Rect {
    let size = editor.session.course.slide_size;
    let width = (size.w as f32 * 0.6).clamp(160.0, 960.0);
    let height = (size.h as f32 * 0.6).clamp(120.0, 720.0);
    Rect {
        x: ((size.w as f32 - width) * 0.5).max(0.0),
        y: ((size.h as f32 - height) * 0.5).max(0.0),
        w: width,
        h: height,
    }
}

/// Insert a web object through the normal object command and select it.
pub fn insert_web_object(editor: &mut Editor, source: WebSource) -> Option<String> {
    if editor.ui.master_view {
        editor.set_status(crate::tl!("Not available in slide masters"));
        return None;
    }
    if editor.selection.slide.is_empty() {
        editor.set_status(crate::tl!("Select a slide first"));
        return None;
    }
    let kind = serde_json::to_value(ObjectKind::Web {
        source,
        trusted: false,
        single_file: false,
    })
    .ok()?;
    let result = editor.run(
        "object.add",
        serde_json::json!({
            "slide": editor.selection.slide,
            "layer": editor.selection.layer,
            "kind": kind,
            "frame": web_frame(editor),
        }),
    )?;
    let id = result.get("id").and_then(serde_json::Value::as_str)?;
    editor.selection.set_many([id.to_owned()]);
    Some(id.to_owned())
}

/// Draw the Insert ▸ Web object window.
pub fn show_web_insert_window(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.ui.show_web_window {
        return;
    }
    let mut open = true;
    let mut close = false;
    let mut chosen_entry: Option<String> = None;
    let mut cancel_pending = false;

    Dialog::new(crate::tl!("Insert web object"), egui::Id::unique(("coursecraft_dialog", "Insert web object")))
        .open(&mut open)
        .width(crate::dialog::DIALOG_MEDIUM)
        .show_with_footer(ctx, |dialog| {
            if let Some(pending) = editor.ui.web_pending_folder.as_ref() {
                dialog.body(|ui| {
                    section(ui, crate::tl!("Choose start page"));
                    ui.label(crate::tl!(
                        "This folder has no index.html. Choose which HTML file to open:"
                    ));
                    for entry in &pending.entries {
                        if ui.button(entry).clicked() {
                            chosen_entry = Some(entry.clone());
                        }
                    }
                    if let Some(error) = &editor.ui.web_error {
                        ui.colored_label(coursecraft_render::palette(ui.ctx()).danger, error);
                    }
                });
                cancel_pending = dialog
                    .actions(Actions::new().cancel(crate::tl!("Cancel")))
                    .is_some();
                return;
            }

            let mut url_valid = false;
            dialog.body(|ui| {
                section(ui, crate::tl!("Web address"));
                let form = Form::new(ui, &[crate::tl!("Address")]);
                let response = form.row(ui, crate::tl!("Address"), |ui, width| {
                    crate::widgets::text_field_sized(
                        ui,
                        [width, coursecraft_render::CONTROL_COMPACT],
                        TextEdit::singleline(&mut editor.ui.web_url)
                            .id_salt("web_insert_url")
                            .hint_text(crate::widgets::hint_text(
                                ui,
                                crate::tl!("https://… or paste <iframe> embed code"),
                            ))
                            .align(crate::i18n::text_edit_align()),
                    )
                });
                let is_empty = editor.ui.web_url.trim().is_empty();
                let normalized = coursecraft_course::normalize_web_url(&editor.ui.web_url);
                url_valid = normalized.is_some();
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    close = try_insert_url(editor);
                }
                if !close
                    && let Some(clean) = &normalized
                    && clean != editor.ui.web_url.trim()
                {
                    form.help(
                        ui,
                        &crate::i18n::translate_with(
                            "Embed URL: {url}",
                            &[("url", &craft_i18n::ltr(clean))],
                        ),
                    );
                }
                if !is_empty && !url_valid {
                    ui.colored_label(
                        coursecraft_render::palette(ui.ctx()).danger,
                        crate::tl!(
                            "Enter an https:// address, link, or <iframe> embed code, or choose a file or folder below."
                        ),
                    );
                } else if let Some(error) = &editor.ui.web_error {
                    ui.colored_label(coursecraft_render::palette(ui.ctx()).danger, error);
                }
                form.help(
                    ui,
                    crate::tl!(
                        "An https:// address, a YouTube, Vimeo, or Google Drive link, or <iframe> embed code. Plays only in the published course (not on the editor canvas or in Preview)."
                    ),
                );

                section(ui, crate::tl!("Local HTML, folder, or PDF"));
                #[cfg(not(target_arch = "wasm32"))]
                {
                    ui.horizontal(|ui| {
                        if ui.button(crate::tl!("Choose HTML file…")).clicked() {
                            requests.push(EditorRequest::PickWebFile);
                            close = true;
                        }
                        if ui.button(crate::tl!("Choose folder…")).clicked() {
                            requests.push(EditorRequest::PickWebFolder);
                            close = true;
                        }
                        if ui.button(crate::tl!("Choose PDF file…")).clicked() {
                            requests.push(EditorRequest::PickWebPdf);
                            close = true;
                        }
                    });
                    help(
                        ui,
                        crate::tl!(
                            "Copy a local HTML file, folder, or PDF file into this project. Plays only in the published course."
                        ),
                    );
                }
                #[cfg(target_arch = "wasm32")]
                {
                    let _ = requests;
                    help(
                        ui,
                        crate::tl!(
                            "HTML files, PDFs, and folders can be added in the desktop editor."
                        ),
                    );
                }
            });
            match dialog.actions(Actions::new().cancel(crate::tl!("Cancel")).primary_enabled(
                crate::tl!("Insert address"),
                url_valid,
                crate::tl!("Enter a valid https:// address, link, or <iframe> embed code"),
            )) {
                Some(Action::Primary) => close = try_insert_url(editor),
                Some(_) => close = true,
                None => {}
            }
        });

    if cancel_pending {
        editor.ui.web_pending_folder = None;
        editor.ui.web_error = None;
    } else if let Some(entry) = chosen_entry
        && let Some(pending) = editor.ui.web_pending_folder.take()
    {
        if insert_web_object(
            editor,
            WebSource::Folder {
                path: pending.path.clone(),
                entry,
            },
        )
        .is_some()
        {
            for (name, bytes) in pending.files {
                editor.add_raw_media(name, bytes.into());
            }
            editor.ui.web_error = None;
            close = true;
        } else {
            editor.ui.web_pending_folder = Some(pending);
            editor.ui.web_error = Some(crate::tl!("Couldn't insert the web object.").to_owned());
        }
    }

    if close || !open {
        editor.ui.show_web_window = false;
        editor.ui.web_error = None;
        editor.ui.web_pending_folder = None;
    }
}

fn try_insert_url(editor: &mut Editor) -> bool {
    let Some(url) = coursecraft_course::normalize_web_url(&editor.ui.web_url) else {
        editor.ui.web_error = Some(crate::tl!("Enter an https:// address with a host.").to_owned());
        return false;
    };
    if insert_web_object(editor, WebSource::Url { url }).is_some() {
        editor.ui.web_url.clear();
        editor.ui.web_error = None;
        true
    } else {
        editor.ui.web_error = Some(crate::tl!("Couldn't insert the web object.").to_owned());
        false
    }
}
