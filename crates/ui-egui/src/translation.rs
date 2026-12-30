//! Translation file dialogs: the target-language prompt and the import report.

use coursecraft_format::translation::TranslationFormat;

use crate::dialog::{self, Action, Actions, Dialog, Form};
use crate::{Editor, EditorRequest};

/// Show the Translations window, the export language prompt and the import report,
/// when open.
pub fn show_translation_windows(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    crate::languages::follow_tags(editor);
    crate::languages::leave_hidden_language(editor);
    crate::languages::show_translations_window(editor, ctx, requests);
    crate::languages::ask_before_closing(editor, ctx);
    show_export_prompt(editor, ctx, requests);
    show_report(editor, ctx);
}

fn show_export_prompt(editor: &mut Editor, ctx: &egui::Context, requests: &mut Vec<EditorRequest>) {
    if !editor.ui.show_export_translation {
        return;
    }
    let mut open = true;
    Dialog::new(
        crate::tl!("Export translation"),
        egui::Id::unique(("coursecraft_dialog", "Export translation")),
    )
    .open(&mut open)
    .width(dialog::DIALOG_MEDIUM)
    .show_with_footer(ctx, |dialog| {
        let mut target = String::new();
        let mut valid = false;
        dialog.body(|ui| {
            let form = Form::new(ui, &[crate::tl!("Target language"), crate::tl!("Format")]);
            form.row(ui, crate::tl!("Target language"), |ui, _| {
                crate::widgets::text_field(
                    ui,
                    egui::TextEdit::singleline(&mut editor.ui.translation_target_language)
                        .id_salt("translation_target_language")
                        .desired_width(160.0)
                        .align(egui::Align2::LEFT_CENTER),
                );
            });
            target = editor.ui.translation_target_language.trim().to_owned();
            valid = coursecraft_course::is_language_tag_valid(&target);
            if !valid && !target.is_empty() {
                ui.label(
                    egui::RichText::new(crate::tl!("Use a tag such as fr, en-GB or pt-BR."))
                        .color(coursecraft_render::palette(ui.ctx()).danger),
                );
            } else {
                form.help(ui, crate::tl!("BCP 47, for example fr or pt-BR"));
            }
            form.row(ui, crate::tl!("Format"), |ui, _| {
                for (format, label) in [
                    (TranslationFormat::Xliff12, "XLIFF 1.2"),
                    (TranslationFormat::Xliff2, "XLIFF 2.0"),
                    (TranslationFormat::Csv, "CSV"),
                ] {
                    let chosen = editor.ui.translation_format == format;
                    if crate::widgets::radio(ui, chosen, label).clicked() {
                        editor.ui.translation_format = format;
                    }
                }
            });
        });
        let actions = Actions::new().cancel(crate::tl!("Cancel")).primary_enabled(
            crate::tl!("Export…"),
            valid,
            crate::tl!("Enter a valid BCP-47 language tag (for example, fr or es-MX)"),
        );
        if let Some(action) = dialog.actions(actions) {
            if action == Action::Primary {
                requests.push(EditorRequest::ExportTranslation {
                    target_language: target,
                    format: editor.ui.translation_format,
                });
            }
            editor.ui.show_export_translation = false;
        }
    });
    if !open {
        editor.ui.show_export_translation = false;
    }
    if !editor.ui.show_export_translation {
        crate::languages::export_prompt_closed(editor);
    }
}

/// Format the engine's XLIFF import report for the report window.
#[must_use]
pub fn import_report_text(report: &serde_json::Value) -> String {
    let applied = report
        .get("applied")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let mut text = crate::i18n::trn_count(
        usize::try_from(applied).unwrap_or(usize::MAX),
        "Applied {n} unit.",
        "Applied {n} units.",
    );
    if let Some(tag) = report.get("language").and_then(serde_json::Value::as_str) {
        let name = coursecraft_course::language_own_name(tag).unwrap_or(tag);
        text.push('\n');
        text.push_str(&crate::i18n::translate_with(
            "The texts went into {language}. The main language stays as it was.",
            &[("language", name)],
        ));
    }
    for (label, key) in [
        (crate::tl!("Missing target"), "missing_target"),
        (crate::tl!("Source changed"), "source_changed"),
        (crate::tl!("Unknown id"), "unknown_ids"),
        (crate::tl!("Placeholder mismatch"), "placeholder_mismatch"),
        (crate::tl!("Too long"), "too_long"),
        (crate::tl!("Unsupported script"), "unsupported_script"),
    ] {
        let Some(list) = report.get(key).and_then(serde_json::Value::as_array) else {
            continue;
        };
        if list.is_empty() {
            continue;
        }
        let ids: Vec<&str> = list.iter().filter_map(serde_json::Value::as_str).collect();
        text.push('\n');
        text.push_str(&crate::i18n::translate_with(
            "{label}: {ids}",
            &[("label", label), ("ids", &crate::i18n::join_list_str(&ids))],
        ));
    }
    text
}

fn show_report(editor: &mut Editor, ctx: &egui::Context) {
    let Some(report) = editor.ui.translation_report.clone() else {
        return;
    };
    let mut open = true;
    Dialog::new(
        crate::tl!("Translation import report"),
        egui::Id::unique(("coursecraft_dialog", "Translation import report")),
    )
    .open(&mut open)
    .width(dialog::DIALOG_MEDIUM)
    .show_with_footer(ctx, |dialog| {
        dialog.body(|ui| {
            ui.add(egui::Label::new(report).wrap());
        });
        if dialog.actions(Actions::close()).is_some() {
            editor.ui.translation_report = None;
        }
    });
    if !open {
        editor.ui.translation_report = None;
    }
}
