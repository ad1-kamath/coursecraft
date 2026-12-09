//! AI Write dialogs: Insert Text and Edit Text (§ M43 step s6).
//!
//! Both flows run one background `EditorRequest::AiChat` at a time, show the
//! result for review before applying, and dispatch a single `coursecraft-engine`
//! command (`object.add` or `text.set`) so each apply is one undo step.

use crate::dialog::Dialog;
use crate::{AiPurpose, Editor, EditorRequest, text_format};
use coursecraft_ai::{
    ChatReply, EditTextMode, MAX_PROMPT_CHARS, MAX_SLIDE_CONTEXT_CHARS, SlideTextContext,
    edit_text_request, insert_text_request, parse_write_reply,
};
use coursecraft_course::{ObjectKind, Paragraph, TextRun};
use coursecraft_render::{SPACE_MD, SPACE_SM, palette};
use egui::{Button, RichText, TextEdit};
use serde_json::json;

/// Which Edit Text preset the author chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditModeChoice {
    #[default]
    Shorter,
    Simpler,
    FixGrammar,
    MoreFormal,
    Friendlier,
    Custom,
}

impl EditModeChoice {
    /// All presets in display order.
    pub const ALL: [Self; 6] = [
        Self::Shorter,
        Self::Simpler,
        Self::FixGrammar,
        Self::MoreFormal,
        Self::Friendlier,
        Self::Custom,
    ];

    /// Translated label shown in the UI.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Shorter => crate::tl!("Shorter"),
            Self::Simpler => crate::tl!("Simpler"),
            Self::FixGrammar => crate::tl!("Fix Spelling and Grammar"),
            Self::MoreFormal => crate::tl!("More Formal"),
            Self::Friendlier => crate::tl!("Friendlier"),
            Self::Custom => crate::tl!("Custom…"),
        }
    }

    fn to_prompt_mode(self, custom: &str) -> EditTextMode {
        match self {
            Self::Shorter => EditTextMode::Shorter,
            Self::Simpler => EditTextMode::Simpler,
            Self::FixGrammar => EditTextMode::FixGrammar,
            Self::MoreFormal => EditTextMode::MoreFormal,
            Self::Friendlier => EditTextMode::Friendlier,
            Self::Custom => EditTextMode::Custom(custom.to_owned()),
        }
    }
}

/// State for the AI › Write › Insert Text dialog.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InsertTextDialogState {
    pub open: bool,
    pub slide_id: String,
    pub prompt: String,
    pub reply: String,
    pub has_reply: bool,
    pub truncated: bool,
    pub running: bool,
    pub error: Option<String>,
    pub course_epoch: u64,
}

/// Target snapshot captured when Edit Text opens.
#[derive(Debug, Clone, PartialEq)]
pub struct EditTextTarget {
    pub slide: String,
    pub object: String,
    pub cell: Option<(usize, usize)>,
    pub is_button: bool,
    pub old_plain: String,
    pub old_runs: Vec<TextRun>,
    pub old_paragraphs: Vec<Paragraph>,
}

/// State for the AI › Write › Edit Text dialog.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EditTextDialogState {
    pub open: bool,
    pub target: Option<EditTextTarget>,
    pub mode: EditModeChoice,
    pub custom_instruction: String,
    pub reply: String,
    pub has_reply: bool,
    pub truncated: bool,
    pub running: bool,
    pub error: Option<String>,
    pub course_epoch: u64,
}

/// Combined per-course state for AI Write dialogs.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiWriteState {
    pub insert: InsertTextDialogState,
    pub edit: EditTextDialogState,
}

/// Open the Insert Text dialog, or AI Settings with a notice if not configured.
pub fn open_insert_text(editor: &mut Editor) {
    if !editor.ai_ready() {
        editor.open_ai_settings_with_notice(crate::tl!("Set up an AI source to draft text."));
        return;
    }
    if editor.ui.master_view || editor.ui.editing_state.is_some() {
        editor.set_status(crate::tl!("Open a slide to insert text."));
        return;
    }
    let slide_id = editor.selection.slide.clone();
    if editor.session.course.slide(&slide_id).is_none() {
        editor.set_status(crate::tl!("Select a slide first."));
        return;
    }
    editor.ui.ai_write.insert = InsertTextDialogState {
        open: true,
        slide_id,
        prompt: String::new(),
        reply: String::new(),
        has_reply: false,
        truncated: false,
        running: false,
        error: None,
        course_epoch: editor.course_epoch,
    };
}

/// Open the Edit Text dialog for the selected text object, or AI Settings if not configured.
pub fn open_edit_text(editor: &mut Editor) {
    if !editor.ai_ready() {
        editor.open_ai_settings_with_notice(crate::tl!("Set up an AI source to edit text."));
        return;
    }
    let targets = match text_format::targets(editor) {
        Ok(list) => list,
        Err(reason) => {
            editor.set_status(reason);
            return;
        }
    };
    let Some(first) = targets.first() else {
        editor.set_status(crate::tl!("Select a text box or shape with text first"));
        return;
    };
    let Some((old_plain, old_runs, old_paragraphs)) = text_format::read_target_text(editor, first)
    else {
        editor.set_status(crate::tl!("Select a text box or shape with text first"));
        return;
    };
    if old_plain.trim().is_empty() {
        editor.set_status(crate::tl!("The selected text box is empty."));
        return;
    }
    let is_button = editor
        .session
        .course
        .slide(&first.slide)
        .and_then(|s| s.object(&first.object))
        .is_some_and(|(o, _)| matches!(o.kind, ObjectKind::Button { .. }));

    editor.ui.ai_write.edit = EditTextDialogState {
        open: true,
        target: Some(EditTextTarget {
            slide: first.slide.clone(),
            object: first.object.clone(),
            cell: first.cell,
            is_button,
            old_plain,
            old_runs,
            old_paragraphs,
        }),
        mode: EditModeChoice::Shorter,
        custom_instruction: String::new(),
        reply: String::new(),
        has_reply: false,
        truncated: false,
        running: false,
        error: None,
        course_epoch: editor.course_epoch,
    };
}

/// Route a finished AI reply to Insert Text or Edit Text.
pub fn set_result(editor: &mut Editor, purpose: AiPurpose, result: Result<ChatReply, String>) {
    match purpose {
        AiPurpose::WriteInsertText => {
            let state = &mut editor.ui.ai_write.insert;
            if !state.running || state.course_epoch != editor.course_epoch {
                return;
            }
            state.running = false;
            match result {
                Ok(chat) => match parse_write_reply(&chat.text) {
                    Ok(parsed) => {
                        state.reply = parsed.text;
                        state.truncated = parsed.truncated || chat.truncated;
                        state.has_reply = true;
                        state.error = None;
                    }
                    Err(msg) => {
                        state.error = Some(msg.to_string());
                    }
                },
                Err(msg) => {
                    state.error = Some(msg);
                }
            }
        }
        AiPurpose::WriteEditText => {
            let state = &mut editor.ui.ai_write.edit;
            if !state.running || state.course_epoch != editor.course_epoch {
                return;
            }
            state.running = false;
            match result {
                Ok(chat) => match parse_write_reply(&chat.text) {
                    Ok(parsed) => {
                        state.reply = parsed.text;
                        state.truncated = parsed.truncated || chat.truncated;
                        state.has_reply = true;
                        state.error = None;
                    }
                    Err(msg) => {
                        state.error = Some(msg.to_string());
                    }
                },
                Err(msg) => {
                    state.error = Some(msg);
                }
            }
        }
        _ => {}
    }
}

/// Forget an in-flight AI Write request after cancellation.
pub fn set_cancelled(editor: &mut Editor, purpose: AiPurpose) {
    match purpose {
        AiPurpose::WriteInsertText => {
            editor.ui.ai_write.insert.running = false;
        }
        AiPurpose::WriteEditText => {
            editor.ui.ai_write.edit.running = false;
        }
        _ => {}
    }
}

fn course_language(editor: &Editor) -> Option<String> {
    editor
        .session
        .course
        .language
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn collect_slide_context(editor: &Editor, slide_id: &str) -> SlideTextContext {
    let language = course_language(editor);
    let Some(slide) = editor.session.course.slide(slide_id) else {
        return SlideTextContext {
            title: String::new(),
            text: String::new(),
            language,
        };
    };
    let mut parts = Vec::new();
    for obj in &slide.objects {
        match &obj.kind {
            ObjectKind::Text { text, runs, .. } => {
                let s = if runs.is_empty() {
                    text.clone()
                } else {
                    runs.iter().map(|r| r.text.as_str()).collect()
                };
                if !s.trim().is_empty() {
                    parts.push(s);
                }
            }
            ObjectKind::Shape {
                text: Some(shape_text),
                ..
            } => {
                let s = if shape_text.runs.is_empty() {
                    shape_text.text.clone()
                } else {
                    shape_text.runs.iter().map(|r| r.text.as_str()).collect()
                };
                if !s.trim().is_empty() {
                    parts.push(s);
                }
            }
            ObjectKind::Button { label, .. } if !label.trim().is_empty() => {
                parts.push(label.clone());
            }
            _ => {}
        }
    }
    let combined: String = parts
        .join("\n\n")
        .chars()
        .take(MAX_SLIDE_CONTEXT_CHARS)
        .collect();
    SlideTextContext {
        title: slide.title.clone(),
        text: combined,
        language,
    }
}

/// Apply the reviewed Insert Text reply as one `object.add` undo step.
pub fn apply_insert_text(editor: &mut Editor, slide_id: &str, text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let size = editor.session.course.slide_size;
    let w = 300.0_f32.min(size.w as f32);
    let lines = trimmed.lines().count().max(1) as f32;
    let h = (36.0 * lines).max(60.0).min(size.h as f32);
    let x = ((size.w as f32 - w) * 0.5).max(0.0);
    let y = ((size.h as f32 - h) * 0.5).max(0.0);

    let theme = &editor.session.course.theme;
    let mut params = json!({
        "slide": slide_id,
        "kind": {
            "type": "text",
            "text": trimmed,
            "style": {
                "font": theme.font,
                "color": theme.text.0,
                "size": 20.0,
            },
            "autofit": "grow",
        },
        "frame": { "x": x, "y": y, "w": w, "h": h },
    });
    if editor.selection.slide == slide_id
        && let Some(ref layer) = editor.selection.layer
    {
        params["layer"] = json!(layer);
    }
    if let Some(result) = editor.run("object.add", params)
        && let Some(id) = result.get("id").and_then(serde_json::Value::as_str)
    {
        editor.selection.slide = slide_id.to_string();
        editor.selection.object = Some(id.to_string());
        editor.selection.also.clear();
        return true;
    }
    false
}

/// Map rewritten plain text back onto `old_runs` and `old_paragraphs`,
/// preserving per-paragraph formatting when paragraph counts match and
/// falling back to the first run's style when the count changes.
#[must_use]
pub fn map_rewritten_runs(
    old_runs: &[TextRun],
    old_paragraphs: &[Paragraph],
    old_plain: &str,
    new_plain: &str,
) -> (Vec<TextRun>, Vec<Paragraph>) {
    let old_paras: Vec<&str> = old_plain.split('\n').collect();
    let new_paras: Vec<&str> = new_plain.split('\n').collect();
    let same_count = old_paras.len() == new_paras.len();

    let new_paragraphs = if old_paragraphs.is_empty() {
        Vec::new()
    } else if same_count {
        (0..new_paras.len())
            .map(|i| old_paragraphs.get(i).cloned().unwrap_or_default())
            .collect()
    } else {
        let first_para = old_paragraphs.first().cloned().unwrap_or_default();
        vec![first_para; new_paras.len()]
    };

    if old_runs.is_empty() {
        return (Vec::new(), new_paragraphs);
    }

    let mut para_first_run: Vec<Option<&TextRun>> = vec![None; old_paras.len().max(1)];
    let mut cur_para = 0usize;
    for run in old_runs {
        for (part_idx, part) in run.text.split('\n').enumerate() {
            if part_idx > 0 {
                cur_para = cur_para.saturating_add(1);
            }
            if !part.is_empty()
                && let Some(slot) = para_first_run.get_mut(cur_para)
                && slot.is_none()
            {
                *slot = Some(run);
            }
        }
    }

    let fallback = old_runs.first();
    let mut new_runs = Vec::with_capacity(new_paras.len());
    for (i, para_text) in new_paras.iter().enumerate() {
        let template = if same_count {
            para_first_run.get(i).copied().flatten().or(fallback)
        } else {
            fallback
        };
        if let Some(tpl) = template {
            let mut run = tpl.clone();
            run.text = if i + 1 < new_paras.len() {
                format!("{para_text}\n")
            } else {
                (*para_text).to_string()
            };
            new_runs.push(run);
        }
    }

    (new_runs, new_paragraphs)
}

/// Apply the reviewed Edit Text reply as one `text.set` undo step.
pub fn apply_edit_text(editor: &mut Editor, target: &EditTextTarget, new_plain: &str) -> bool {
    let trimmed = new_plain.trim();
    if trimmed.is_empty() {
        return false;
    }
    let mut params = json!({
        "slide": target.slide,
        "object": target.object,
        "text": trimmed,
    });
    if let Some((row, col)) = target.cell {
        params["row"] = json!(row);
        params["column"] = json!(col);
    }
    if !target.is_button {
        let (runs, paragraphs) = map_rewritten_runs(
            &target.old_runs,
            &target.old_paragraphs,
            &target.old_plain,
            trimmed,
        );
        if !runs.is_empty() {
            params["runs"] = json!(runs);
        }
        if !paragraphs.is_empty() {
            params["paragraphs"] = json!(paragraphs);
        }
    }
    if editor.run("text.set", params).is_some() {
        if let Some(edit) = editor.ui.inline_edit.as_mut()
            && edit.slide == target.slide
            && edit.object == target.object
            && edit.cell == target.cell
        {
            edit.buffer = trimmed.to_string();
            edit.original = trimmed.to_string();
        }
        return true;
    }
    false
}

/// Draw any open AI Write dialogs (`Insert Text`, `Edit Text`).
pub fn show_ai_write_windows(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    show_insert_text_window(editor, ctx, requests);
    show_edit_text_window(editor, ctx, requests);
}

fn show_insert_text_window(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.ui.ai_write.insert.open {
        return;
    }
    let p = palette(ctx);
    let mut open = true;
    let mut close = false;
    let mut generate = false;
    let mut insert = false;
    let mut cancel_request = false;

    Dialog::new(crate::tl!("Insert Text with AI"))
        .width(480.0)
        .open(&mut open)
        .resizable(true)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                let state = &mut editor.ui.ai_write.insert;
                ui.label(crate::tl!("What should this text say?"));
                ui.add_space(SPACE_SM);
                let prompt_edit = TextEdit::multiline(&mut state.prompt)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .char_limit(MAX_PROMPT_CHARS);
                ui.add_enabled(!state.running, prompt_edit)
                    .on_disabled_hover_text(crate::tl!("Wait for the AI reply to finish"));

                ui.add_space(SPACE_SM);
                ui.horizontal(|ui| {
                    let can_generate = !state.running && !state.prompt.trim().is_empty();
                    let label = if state.has_reply {
                        crate::tl!("Try Again")
                    } else {
                        crate::tl!("Generate")
                    };
                    if ui
                        .add_enabled(can_generate, Button::new(label))
                        .on_disabled_hover_text(crate::tl!("Enter a prompt first"))
                        .clicked()
                    {
                        generate = true;
                    }
                    if state.running {
                        ui.add(egui::Spinner::new());
                        ui.label(crate::tl!("Drafting text…"));
                        if ui.button(crate::tl!("Cancel")).clicked() {
                            cancel_request = true;
                        }
                    }
                });

                if let Some(err) = &state.error {
                    ui.add_space(SPACE_SM);
                    ui.label(RichText::new(err).color(p.danger));
                }

                if state.has_reply {
                    ui.add_space(SPACE_MD);
                    ui.label(crate::tl!("Review before inserting:"));
                    if state.truncated {
                        ui.label(
                            RichText::new(crate::tl!(
                                "The reply was shortened to fit the maximum length."
                            ))
                            .small()
                            .color(p.text_secondary),
                        );
                    }
                    ui.add_space(SPACE_SM);
                    ui.add(
                        TextEdit::multiline(&mut state.reply)
                            .desired_rows(6)
                            .desired_width(f32::INFINITY),
                    );
                }
            });

            dialog.footer(|ui| {
                let state = &editor.ui.ai_write.insert;
                ui.add_space(SPACE_SM);
                ui.horizontal(|ui| {
                    let can_insert =
                        state.has_reply && !state.running && !state.reply.trim().is_empty();
                    if ui
                        .add_enabled(can_insert, Button::new(crate::tl!("Insert")))
                        .on_disabled_hover_text(crate::tl!("Generate text first"))
                        .clicked()
                    {
                        insert = true;
                    }
                    if ui.button(crate::tl!("Cancel")).clicked() {
                        close = true;
                    }
                });
            });
        });

    if !open {
        close = true;
    }

    if cancel_request {
        editor.ui.ai_write.insert.running = false;
        requests.push(EditorRequest::CancelAi(AiPurpose::WriteInsertText));
    }
    if generate {
        let slide_id = editor.ui.ai_write.insert.slide_id.clone();
        let prompt = editor.ui.ai_write.insert.prompt.clone();
        let context = collect_slide_context(editor, &slide_id);
        let request = insert_text_request(&prompt, &context);
        let state = &mut editor.ui.ai_write.insert;
        state.running = true;
        state.error = None;
        state.course_epoch = editor.course_epoch;
        requests.push(EditorRequest::AiChat {
            purpose: AiPurpose::WriteInsertText,
            request,
        });
    }
    if insert {
        let slide_id = editor.ui.ai_write.insert.slide_id.clone();
        let reply = editor.ui.ai_write.insert.reply.clone();
        if apply_insert_text(editor, &slide_id, &reply) {
            editor.ui.ai_write.insert.open = false;
        }
    } else if close {
        if editor.ui.ai_write.insert.running {
            requests.push(EditorRequest::CancelAi(AiPurpose::WriteInsertText));
        }
        editor.ui.ai_write.insert.running = false;
        editor.ui.ai_write.insert.open = false;
    }
}

fn show_edit_text_window(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.ui.ai_write.edit.open {
        return;
    }
    let p = palette(ctx);
    let mut open = true;
    let mut close = false;
    let mut generate = false;
    let mut replace = false;
    let mut cancel_request = false;

    Dialog::new(crate::tl!("Edit Text with AI"))
        .width(520.0)
        .open(&mut open)
        .resizable(true)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                let state = &mut editor.ui.ai_write.edit;
                ui.label(crate::tl!("Choose how to rewrite the selected text:"));
                ui.add_space(SPACE_SM);
                ui.horizontal_wrapped(|ui| {
                    for choice in EditModeChoice::ALL {
                        ui.add_enabled_ui(!state.running, |ui| {
                            ui.selectable_value(&mut state.mode, choice, choice.label());
                        })
                        .response
                        .on_disabled_hover_text(crate::tl!("Wait for the AI reply to finish"));
                    }
                });
                if state.mode == EditModeChoice::Custom {
                    ui.add_space(SPACE_SM);
                    ui.add_enabled(
                        !state.running,
                        TextEdit::singleline(&mut state.custom_instruction)
                            .hint_text(crate::tl!("Describe how to rewrite the text…"))
                            .desired_width(f32::INFINITY)
                            .char_limit(MAX_PROMPT_CHARS),
                    )
                    .on_disabled_hover_text(crate::tl!("Wait for the AI reply to finish"));
                }

                ui.add_space(SPACE_SM);
                ui.horizontal(|ui| {
                    let custom_ok = state.mode != EditModeChoice::Custom
                        || !state.custom_instruction.trim().is_empty();
                    let can_generate = !state.running && custom_ok && state.target.is_some();
                    let label = if state.has_reply {
                        crate::tl!("Try Again")
                    } else {
                        crate::tl!("Generate")
                    };
                    if ui
                        .add_enabled(can_generate, Button::new(label))
                        .on_disabled_hover_text(crate::tl!("Enter an editing instruction first"))
                        .clicked()
                    {
                        generate = true;
                    }
                    if state.running {
                        ui.add(egui::Spinner::new());
                        ui.label(crate::tl!("Rewriting text…"));
                        if ui.button(crate::tl!("Cancel")).clicked() {
                            cancel_request = true;
                        }
                    }
                });

                if let Some(err) = &state.error {
                    ui.add_space(SPACE_SM);
                    ui.label(RichText::new(err).color(p.danger));
                }

                if let Some(target) = &state.target {
                    ui.add_space(SPACE_MD);
                    ui.label(RichText::new(crate::tl!("Before")).strong());
                    let mut before_preview = target.old_plain.clone();
                    ui.add_enabled(
                        false,
                        TextEdit::multiline(&mut before_preview)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY),
                    )
                    .on_disabled_hover_text(crate::tl!("Original text (read-only)"));
                }

                if state.has_reply {
                    ui.add_space(SPACE_SM);
                    ui.label(RichText::new(crate::tl!("After")).strong());
                    if state.truncated {
                        ui.label(
                            RichText::new(crate::tl!(
                                "The reply was shortened to fit the maximum length."
                            ))
                            .small()
                            .color(p.text_secondary),
                        );
                    }
                    ui.add(
                        TextEdit::multiline(&mut state.reply)
                            .desired_rows(5)
                            .desired_width(f32::INFINITY),
                    );
                }
            });

            dialog.footer(|ui| {
                let state = &editor.ui.ai_write.edit;
                ui.add_space(SPACE_SM);
                ui.horizontal(|ui| {
                    let can_replace = state.has_reply
                        && !state.running
                        && !state.reply.trim().is_empty()
                        && state.target.is_some();
                    if ui
                        .add_enabled(can_replace, Button::new(crate::tl!("Replace")))
                        .on_disabled_hover_text(crate::tl!("Generate rewritten text first"))
                        .clicked()
                    {
                        replace = true;
                    }
                    if ui.button(crate::tl!("Cancel")).clicked() {
                        close = true;
                    }
                });
            });
        });

    if !open {
        close = true;
    }

    if cancel_request {
        editor.ui.ai_write.edit.running = false;
        requests.push(EditorRequest::CancelAi(AiPurpose::WriteEditText));
    }
    if generate {
        let lang = course_language(editor);
        let state = &mut editor.ui.ai_write.edit;
        if let Some(target) = &state.target {
            let mode = state.mode.to_prompt_mode(&state.custom_instruction);
            let request = edit_text_request(&target.old_plain, &mode, lang.as_deref());
            state.running = true;
            state.error = None;
            state.course_epoch = editor.course_epoch;
            requests.push(EditorRequest::AiChat {
                purpose: AiPurpose::WriteEditText,
                request,
            });
        }
    }
    if replace {
        let target = editor.ui.ai_write.edit.target.clone();
        let reply = editor.ui.ai_write.edit.reply.clone();
        if let Some(target) = target
            && apply_edit_text(editor, &target, &reply)
        {
            editor.ui.ai_write.edit.open = false;
        }
    } else if close {
        if editor.ui.ai_write.edit.running {
            requests.push(EditorRequest::CancelAi(AiPurpose::WriteEditText));
        }
        editor.ui.ai_write.edit.running = false;
        editor.ui.ai_write.edit.open = false;
    }
}

#[cfg(test)]
mod m43_s6_ai_write_tests {
    use super::*;
    use crate::test_harness::TestHarness;
    use coursecraft_course::{Color, Course, ListKind, ObjectKind, Paragraph, TextRun};

    const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

    fn make_run(text: &str, bold: bool, size: f32) -> TextRun {
        TextRun {
            text: text.to_string(),
            bold: Some(bold),
            weight: None,
            italic: None,
            underline: None,
            strikethrough: None,
            baseline: None,
            letter_spacing: None,
            size: Some(size),
            color: None,
            link: None,
            font: None,
            highlight: None,
            shadow: None,
        }
    }

    #[test]
    fn m43_s6_insert_text_applies_theme_body_style_in_one_undo_step() {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);
        let slide_id = h.editor.selection.slide.clone();
        let before_count = h
            .editor
            .session
            .course
            .slide(&slide_id)
            .expect("slide")
            .objects
            .len();
        let expected_font = h.editor.session.course.theme.font.clone();
        let expected_color: Color = h.editor.session.course.theme.text.clone();

        // Simulate receiving a fake ChatReply and clicking Insert.
        h.editor.ui.ai_write.insert.open = true;
        h.editor.ui.ai_write.insert.slide_id = slide_id.clone();
        h.editor.ui.ai_write.insert.running = true;
        h.editor.ui.ai_write.insert.course_epoch = h.editor.course_epoch;
        h.editor.set_ai_result(
            AiPurpose::WriteInsertText,
            Ok(ChatReply {
                text: "```\nWelcome to the safety module.\n```".to_string(),
                truncated: false,
            }),
        );
        assert!(h.editor.ui.ai_write.insert.has_reply);
        assert_eq!(
            h.editor.ui.ai_write.insert.reply,
            "Welcome to the safety module."
        );

        let reply = h.editor.ui.ai_write.insert.reply.clone();
        assert!(apply_insert_text(&mut h.editor, &slide_id, &reply));

        let slide = h.editor.session.course.slide(&slide_id).expect("slide");
        assert_eq!(slide.objects.len(), before_count + 1);
        let added = slide.objects.last().expect("added object");
        match &added.kind {
            ObjectKind::Text { text, style, .. } => {
                assert_eq!(text, "Welcome to the safety module.");
                assert_eq!(style.font, expected_font);
                assert_eq!(style.color, expected_color);
                assert!((style.size - 20.0).abs() < f32::EPSILON);
            }
            other => panic!("expected Text object, got {other:?}"),
        }

        assert!(h.editor.session.undo().is_ok());
        let after_undo = h
            .editor
            .session
            .course
            .slide(&slide_id)
            .expect("slide")
            .objects
            .len();
        assert_eq!(after_undo, before_count);
    }

    #[test]
    fn m43_s6_edit_text_preserves_paragraph_styles_and_falls_back_when_count_changes() {
        let old_runs = vec![
            make_run("Heading", true, 28.0),
            make_run("\n", false, 16.0),
            make_run("Body line", false, 16.0),
        ];
        let p1 = Paragraph {
            space_after: 12.0,
            ..Default::default()
        };
        let p2 = Paragraph {
            list: ListKind::Bullet,
            ..Default::default()
        };
        let old_paras = vec![p1.clone(), p2.clone()];

        // Same paragraph count: each paragraph keeps its own first run style and Paragraph settings.
        let (same_runs, same_paras) = map_rewritten_runs(
            &old_runs,
            &old_paras,
            "Heading\nBody line",
            "New Title\nShorter body",
        );
        assert_eq!(same_runs.len(), 2);
        assert_eq!(same_runs[0].text, "New Title\n");
        assert_eq!(same_runs[0].bold, Some(true));
        assert_eq!(same_runs[0].size, Some(28.0));
        assert_eq!(same_runs[1].text, "Shorter body");
        assert_eq!(same_runs[1].bold, Some(false));
        assert_eq!(same_runs[1].size, Some(16.0));
        assert_eq!(same_paras, vec![p1.clone(), p2]);

        // Changed paragraph count: every paragraph gets the first run's style and first Paragraph.
        let (diff_runs, diff_paras) = map_rewritten_runs(
            &old_runs,
            &old_paras,
            "Heading\nBody line",
            "One\nTwo\nThree",
        );
        assert_eq!(diff_runs.len(), 3);
        assert_eq!(diff_runs[0].text, "One\n");
        assert_eq!(diff_runs[1].text, "Two\n");
        assert_eq!(diff_runs[2].text, "Three");
        for run in &diff_runs {
            assert_eq!(run.bold, Some(true));
            assert_eq!(run.size, Some(28.0));
        }
        assert_eq!(diff_paras, vec![p1.clone(), p1.clone(), p1]);

        assert_edit_text_one_undo_step();
    }

    fn assert_edit_text_one_undo_step() {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);
        let slide_id = h.editor.selection.slide.clone();
        assert!(apply_insert_text(&mut h.editor, &slide_id, "First\nSecond"));
        let obj_id = h.editor.selection.object.clone().expect("selected");
        let target = EditTextTarget {
            slide: slide_id.clone(),
            object: obj_id.clone(),
            cell: None,
            is_button: false,
            old_plain: "First\nSecond".to_string(),
            old_runs: vec![
                make_run("First\n", true, 24.0),
                make_run("Second", false, 18.0),
            ],
            old_paragraphs: vec![Paragraph::default(), Paragraph::default()],
        };
        assert!(apply_edit_text(&mut h.editor, &target, "Alpha\nBeta"));
        let obj = h
            .editor
            .session
            .course
            .slide(&slide_id)
            .and_then(|s| s.object(&obj_id))
            .map(|(o, _)| o)
            .expect("object");
        match &obj.kind {
            ObjectKind::Text { text, runs, .. } => {
                assert_eq!(text, "Alpha\nBeta");
                assert_eq!(runs.len(), 2);
                assert_eq!(runs[0].bold, Some(true));
                assert_eq!(runs[1].bold, Some(false));
            }
            other => panic!("expected Text, got {other:?}"),
        }
        assert!(h.editor.session.undo().is_ok());
        let obj_after_undo = h
            .editor
            .session
            .course
            .slide(&slide_id)
            .and_then(|s| s.object(&obj_id))
            .map(|(o, _)| o)
            .expect("object");
        match &obj_after_undo.kind {
            ObjectKind::Text { text, .. } => assert_eq!(text, "First\nSecond"),
            other => panic!("expected Text, got {other:?}"),
        }
    }

    #[test]
    fn m43_s6_not_ready_opens_ai_settings_with_message() {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);
        assert!(!h.editor.ai_ready());
        open_insert_text(&mut h.editor);
        assert!(h.editor.ui.ai.open);
        assert!(!h.editor.ui.ai_write.insert.open);
        assert_eq!(
            h.editor.ui.ai.notice.as_deref(),
            Some("Set up an AI source to draft text.")
        );
    }
}
