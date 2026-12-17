//! AI Write dialogs: Insert Text, Edit Text, and Summary (§ M43 steps s6–s7).
//!
//! Each flow runs one background `EditorRequest::AiChat` at a time, shows the
//! result for review before applying, and dispatches `coursecraft-engine`
//! commands (`object.add`, `text.set`, or `slide.add` + `object.add` in one
//! batch) so each apply is one undo step.

use crate::dialog::Dialog;
use crate::{AiPurpose, Editor, EditorRequest, text_format};
use coursecraft_ai::{
    ChatReply, EditTextMode, MAX_PROMPT_CHARS, MAX_SLIDE_CONTEXT_CHARS, MAX_SUMMARY_INPUT_CHARS,
    SlideTextContext, edit_text_request, insert_text_request, parse_summary_bullets,
    parse_write_reply, summary_request,
};
use coursecraft_course::{Course, ListKind, ObjectKind, Paragraph, Slide, TextRun};
use coursecraft_render::{SPACE_MD, SPACE_SM, palette};
use egui::{Button, RichText, TextEdit};
use serde_json::json;
use std::collections::BTreeSet;

/// Engine `text.set` (`MAX_TEXT`) rejects text longer than 4096 UTF-8 bytes.
const MAX_ENGINE_TEXT_BYTES: usize = 4096;

/// Truncate `text` to at most `max_bytes` UTF-8 bytes on a char boundary.
fn cap_utf8_bytes(text: &str, max_bytes: usize) -> (&str, bool) {
    if text.len() <= max_bytes {
        return (text, false);
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    (text.get(..end).unwrap_or_default(), true)
}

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

/// Scope of slides included in an AI Summary slide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SummaryScope {
    #[default]
    ThisScene,
    WholeCourse,
}

/// State for the AI › Write › Summary dialog.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SummaryDialogState {
    pub open: bool,
    pub slide_id: String,
    pub scope: SummaryScope,
    pub reply_text: String,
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
    pub summary: SummaryDialogState,
}

/// Open the Insert Text dialog, or AI Settings with a notice if not configured.
pub fn open_insert_text(editor: &mut Editor) {
    if !editor.ai_ready() {
        editor.open_ai_settings_with_notice(crate::tl!("Set up an AI source to draft text."));
        return;
    }
    if editor.ui.story_view || editor.ui.master_view || editor.is_editing_custom_state() {
        editor.set_status(crate::tl!("Open a slide to insert text."));
        return;
    }
    let slide_id = editor.selection.slide.clone();
    if editor.session.course.slide(&slide_id).is_none() {
        editor.set_status(crate::tl!("Select a slide first."));
        return;
    }
    if editor.ui.ai_write.insert.running {
        editor.request(EditorRequest::CancelAi(AiPurpose::WriteInsertText));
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
            editor.set_status(crate::tl!(reason));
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

    if editor.ui.ai_write.edit.running {
        editor.request(EditorRequest::CancelAi(AiPurpose::WriteEditText));
    }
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

/// Open the Summary dialog, or AI Settings with a notice if not configured.
pub fn open_summary(editor: &mut Editor) {
    if !editor.ai_ready() {
        editor.open_ai_settings_with_notice(crate::tl!(
            "Set up an AI source to create a summary slide."
        ));
        return;
    }
    if editor.session.course.slides().next().is_none() {
        editor.set_status(crate::tl!("Add a slide first."));
        return;
    }
    if editor.ui.ai_write.summary.running {
        editor.request(EditorRequest::CancelAi(AiPurpose::WriteSummary));
    }
    editor.ui.ai_write.summary = SummaryDialogState {
        open: true,
        slide_id: editor.selection.slide.clone(),
        scope: SummaryScope::ThisScene,
        reply_text: String::new(),
        has_reply: false,
        truncated: false,
        running: false,
        error: None,
        course_epoch: editor.course_epoch,
    };
}

/// Route a finished AI reply to Insert Text, Edit Text, or Summary.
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
                        let (capped, byte_truncated) =
                            cap_utf8_bytes(&parsed.text, MAX_ENGINE_TEXT_BYTES);
                        state.reply = capped.to_owned();
                        state.truncated = parsed.truncated || byte_truncated || chat.truncated;
                        state.has_reply = true;
                        state.error = None;
                    }
                    Err(msg) => {
                        state.error = Some(crate::tl!(msg).to_string());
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
                        let (capped, byte_truncated) =
                            cap_utf8_bytes(&parsed.text, MAX_ENGINE_TEXT_BYTES);
                        state.reply = capped.to_owned();
                        state.truncated = parsed.truncated || byte_truncated || chat.truncated;
                        state.has_reply = true;
                        state.error = None;
                    }
                    Err(msg) => {
                        state.error = Some(crate::tl!(msg).to_string());
                    }
                },
                Err(msg) => {
                    state.error = Some(msg);
                }
            }
        }
        AiPurpose::WriteSummary => {
            let state = &mut editor.ui.ai_write.summary;
            if !state.running || state.course_epoch != editor.course_epoch {
                return;
            }
            state.running = false;
            match result {
                Ok(chat) => match parse_summary_bullets(&chat.text) {
                    Ok(bullets) => {
                        let joined = bullets.join("\n");
                        let (capped, byte_truncated) =
                            cap_utf8_bytes(&joined, MAX_ENGINE_TEXT_BYTES);
                        state.reply_text = normalize_summary_bullets(capped).join("\n");
                        state.truncated = byte_truncated || chat.truncated;
                        state.has_reply = true;
                        state.error = None;
                    }
                    Err(msg) => {
                        state.error = Some(crate::tl!(msg).to_string());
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
        AiPurpose::WriteSummary => {
            editor.ui.ai_write.summary.running = false;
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

fn collect_slide_object_text(slide: &Slide, include_question: bool) -> Vec<String> {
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
    if include_question
        && let Some(q) = &slide.question
        && !q.prompt.trim().is_empty()
    {
        parts.push(q.prompt.clone());
    }
    parts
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
    let parts = collect_slide_object_text(slide, false);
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

fn push_capped(out: &mut String, out_chars: &mut usize, chunk: &str, max_chars: usize) -> bool {
    if *out_chars >= max_chars {
        return false;
    }
    let remaining = max_chars.saturating_sub(*out_chars);
    for ch in chunk.chars().take(remaining) {
        out.push(ch);
        *out_chars = out_chars.saturating_add(1);
    }
    *out_chars < max_chars
}

/// Collect slide titles, visible text, question prompts, and notes for AI Summary,
/// capped cleanly at `max_chars` characters on char boundaries.
#[must_use]
pub fn collect_summary_source(
    course: &Course,
    current_slide: &str,
    scope: SummaryScope,
    max_chars: usize,
) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let slides: Vec<&Slide> = match scope {
        SummaryScope::ThisScene => {
            let scene = course
                .scenes
                .iter()
                .find(|sc| sc.slides.iter().any(|s| s.id == current_slide))
                .or_else(|| course.scenes.first());
            scene
                .map(|sc| sc.slides.iter().collect())
                .unwrap_or_default()
        }
        SummaryScope::WholeCourse => course.slides().collect(),
    };

    let mut out = String::new();
    let mut out_chars = 0usize;
    let mut first_slide = true;

    for slide in slides {
        let mut slide_parts = Vec::new();
        if !slide.title.trim().is_empty() {
            slide_parts.push(format!("Slide: {}", slide.title.trim()));
        }
        slide_parts.extend(collect_slide_object_text(slide, true));
        if !slide.notes.trim().is_empty() {
            slide_parts.push(format!("Notes: {}", slide.notes.trim()));
        }
        if slide_parts.is_empty() {
            continue;
        }
        if !first_slide && !push_capped(&mut out, &mut out_chars, "\n\n", max_chars) {
            break;
        }
        first_slide = false;
        let block = slide_parts.join("\n");
        if !push_capped(&mut out, &mut out_chars, &block, max_chars) {
            break;
        }
    }

    out
}

/// Determine which slide the Summary slide should be inserted after.
#[must_use]
pub fn summary_insert_after(
    course: &Course,
    current_slide: &str,
    scope: SummaryScope,
) -> Option<String> {
    match scope {
        SummaryScope::ThisScene => {
            let scene = course
                .scenes
                .iter()
                .find(|sc| sc.slides.iter().any(|s| s.id == current_slide))
                .or_else(|| course.scenes.first())?;
            scene.slides.last().map(|s| s.id.clone())
        }
        SummaryScope::WholeCourse => course
            .slides()
            .find(|s| s.id == current_slide)
            .map(|s| s.id.clone())
            .or_else(|| {
                course
                    .scenes
                    .iter()
                    .rev()
                    .find_map(|sc| sc.slides.last())
                    .map(|s| s.id.clone())
            }),
    }
}

fn normalize_summary_bullets(bullets_text: &str) -> Vec<String> {
    bullets_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// Insert a new `"Summary"` slide with a title and bulleted body in one undo step.
pub fn apply_summary_slide(
    editor: &mut Editor,
    current_slide: &str,
    scope: SummaryScope,
    bullets_text: &str,
) -> bool {
    let bullets = normalize_summary_bullets(bullets_text);
    if bullets.is_empty() {
        return false;
    }
    let body_text = bullets.join("\n");
    if body_text.len() > MAX_ENGINE_TEXT_BYTES {
        return false;
    }

    let taken: BTreeSet<&str> = editor.session.course.all_slide_ids().collect();
    let mut n = 1usize;
    let new_slide_id = loop {
        let candidate = format!("slide{n}");
        if !taken.contains(candidate.as_str()) {
            break candidate;
        }
        n = n.saturating_add(1);
    };

    let after = summary_insert_after(&editor.session.course, current_slide, scope);
    let mut slide_params = json!({
        "id": new_slide_id,
        "title": "Summary",
    });
    if let Some(after_id) = after {
        slide_params["after"] = json!(after_id);
    }

    let size = editor.session.course.slide_size;
    let margin = 60.0_f32.min(size.w as f32 * 0.1);
    let content_w = (size.w as f32 - margin * 2.0).max(120.0);
    let title_y = 40.0_f32.min(size.h as f32 * 0.1);
    let title_h = 60.0_f32.min(size.h as f32 * 0.2);
    let body_y = title_y + title_h + 16.0;
    let body_h = (size.h as f32 - body_y - margin).max(100.0);

    let theme = &editor.session.course.theme;
    let title_params = json!({
        "slide": new_slide_id,
        "kind": {
            "type": "text",
            "text": "Summary",
            "style": {
                "font": theme.heading_font_or_body(),
                "weight": theme.heading_font_weight,
                "color": theme.text.0,
                "size": 36.0,
            },
            "autofit": "grow",
        },
        "frame": { "x": margin, "y": title_y, "w": content_w, "h": title_h },
    });

    let paragraphs = vec![
        Paragraph {
            list: ListKind::Bullet,
            ..Paragraph::default()
        };
        bullets.len()
    ];
    let body_params = json!({
        "slide": new_slide_id,
        "kind": {
            "type": "text",
            "text": body_text,
            "style": {
                "font": theme.font,
                "weight": theme.font_weight,
                "color": theme.text.0,
                "size": 20.0,
            },
            "paragraphs": paragraphs,
            "autofit": "grow",
        },
        "frame": { "x": margin, "y": body_y, "w": content_w, "h": body_h },
    });

    let steps = [
        ("slide.add".to_owned(), slide_params),
        ("object.add".to_owned(), title_params),
        ("object.add".to_owned(), body_params),
    ];
    if editor.run_batch(&steps).is_some() {
        editor.ui.story_view = false;
        editor.ui.master_view = false;
        editor.ui.feedback_layouts_view = false;
        editor.ui.pending_apply_feedback = None;
        editor.ui.editing_state = None;
        editor.selection.slide = new_slide_id;
        editor.selection.layer = None;
        editor.selection.object = None;
        editor.selection.also.clear();
        return true;
    }
    false
}

/// Apply the reviewed Insert Text reply as one `object.add` undo step.
pub fn apply_insert_text(editor: &mut Editor, slide_id: &str, text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_ENGINE_TEXT_BYTES {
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
        if editor.selection.slide != slide_id {
            editor.selection.layer = None;
        }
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
    if trimmed.is_empty() || trimmed.len() > MAX_ENGINE_TEXT_BYTES {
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

fn try_insert_text_from_dialog(editor: &mut Editor) {
    let slide_id = editor.ui.ai_write.insert.slide_id.clone();
    let reply = editor.ui.ai_write.insert.reply.clone();
    if apply_insert_text(editor, &slide_id, &reply) {
        editor.ui.ai_write.insert.open = false;
        editor.ui.ai_write.insert.error = None;
    } else {
        let trimmed = reply.trim();
        let msg = if trimmed.is_empty() {
            crate::tl!("Enter some text before inserting.").to_owned()
        } else if trimmed.len() > MAX_ENGINE_TEXT_BYTES {
            crate::tl!("Text is too long (maximum 4,096 bytes). Shorten it before inserting.")
                .to_owned()
        } else {
            editor
                .ui
                .last_error
                .as_ref()
                .map(|(err, _)| err.clone())
                .unwrap_or_else(|| crate::tl!("Could not insert text on this slide.").to_owned())
        };
        editor.ui.ai_write.insert.error = Some(msg);
    }
}

fn try_edit_text_from_dialog(editor: &mut Editor) {
    let target = editor.ui.ai_write.edit.target.clone();
    let reply = editor.ui.ai_write.edit.reply.clone();
    if let Some(target) = target {
        if apply_edit_text(editor, &target, &reply) {
            editor.ui.ai_write.edit.open = false;
            editor.ui.ai_write.edit.error = None;
        } else {
            let trimmed = reply.trim();
            let msg = if trimmed.is_empty() {
                crate::tl!("Enter some text before replacing.").to_owned()
            } else if trimmed.len() > MAX_ENGINE_TEXT_BYTES {
                crate::tl!("Text is too long (maximum 4,096 bytes). Shorten it before replacing.")
                    .to_owned()
            } else {
                editor
                    .ui
                    .last_error
                    .as_ref()
                    .map(|(err, _)| err.clone())
                    .unwrap_or_else(|| crate::tl!("Could not update the selected text.").to_owned())
            };
            editor.ui.ai_write.edit.error = Some(msg);
        }
    }
}

fn try_summary_from_dialog(editor: &mut Editor) {
    let slide_id = editor.ui.ai_write.summary.slide_id.clone();
    let scope = editor.ui.ai_write.summary.scope;
    let reply_text = editor.ui.ai_write.summary.reply_text.clone();
    if apply_summary_slide(editor, &slide_id, scope, &reply_text) {
        editor.ui.ai_write.summary.open = false;
        editor.ui.ai_write.summary.error = None;
    } else {
        let bullets = normalize_summary_bullets(&reply_text);
        let msg = if bullets.is_empty() {
            crate::tl!("Enter at least one bullet point before inserting.").to_owned()
        } else if bullets.join("\n").len() > MAX_ENGINE_TEXT_BYTES {
            crate::tl!(
                "Summary text is too long (maximum 4,096 bytes). Shorten it before inserting."
            )
            .to_owned()
        } else {
            editor
                .ui
                .last_error
                .as_ref()
                .map(|(err, _)| err.clone())
                .unwrap_or_else(|| crate::tl!("Could not insert summary slide.").to_owned())
        };
        editor.ui.ai_write.summary.error = Some(msg);
    }
}

/// Draw any open AI Write dialogs (`Insert Text`, `Edit Text`, `Summary`).
pub fn show_ai_write_windows(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    show_insert_text_window(editor, ctx, requests);
    show_edit_text_window(editor, ctx, requests);
    show_summary_window(editor, ctx, requests);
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
                        crate::widgets::spinner(ui);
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
        try_insert_text_from_dialog(editor);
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
                        crate::widgets::spinner(ui);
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
        try_edit_text_from_dialog(editor);
    } else if close {
        if editor.ui.ai_write.edit.running {
            requests.push(EditorRequest::CancelAi(AiPurpose::WriteEditText));
        }
        editor.ui.ai_write.edit.running = false;
        editor.ui.ai_write.edit.open = false;
    }
}

fn show_summary_window(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.ui.ai_write.summary.open {
        return;
    }
    let p = palette(ctx);
    let mut open = true;
    let mut close = false;
    let mut generate = false;
    let mut insert = false;
    let mut cancel_request = false;

    Dialog::new(crate::tl!("Summary Slide with AI"))
        .width(500.0)
        .open(&mut open)
        .resizable(true)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                let state = &mut editor.ui.ai_write.summary;
                ui.label(crate::tl!("What should the summary cover?"));
                ui.add_space(SPACE_SM);
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!state.running, |ui| {
                        ui.radio_value(
                            &mut state.scope,
                            SummaryScope::ThisScene,
                            crate::tl!("This scene"),
                        );
                        ui.radio_value(
                            &mut state.scope,
                            SummaryScope::WholeCourse,
                            crate::tl!("Whole course"),
                        );
                    })
                    .response
                    .on_disabled_hover_text(crate::tl!("Wait for the AI reply to finish"));
                });

                ui.add_space(SPACE_SM);
                ui.horizontal(|ui| {
                    let can_generate = !state.running;
                    let label = if state.has_reply {
                        crate::tl!("Try Again")
                    } else {
                        crate::tl!("Generate")
                    };
                    if ui
                        .add_enabled(can_generate, Button::new(label))
                        .on_disabled_hover_text(crate::tl!("Wait for the AI reply to finish"))
                        .clicked()
                    {
                        generate = true;
                    }
                    if state.running {
                        crate::widgets::spinner(ui);
                        ui.label(crate::tl!("Generating summary…"));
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
                    ui.label(crate::tl!("Review bullet points (one per line):"));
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
                        TextEdit::multiline(&mut state.reply_text)
                            .desired_rows(8)
                            .desired_width(f32::INFINITY),
                    );
                }
            });

            dialog.footer(|ui| {
                let state = &editor.ui.ai_write.summary;
                ui.add_space(SPACE_SM);
                ui.horizontal(|ui| {
                    let can_insert =
                        state.has_reply && !state.running && !state.reply_text.trim().is_empty();
                    if ui
                        .add_enabled(can_insert, Button::new(crate::tl!("Insert Slide")))
                        .on_disabled_hover_text(crate::tl!("Generate summary first"))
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
        editor.ui.ai_write.summary.running = false;
        requests.push(EditorRequest::CancelAi(AiPurpose::WriteSummary));
    }
    if generate {
        let slide_id = editor.ui.ai_write.summary.slide_id.clone();
        let scope = editor.ui.ai_write.summary.scope;
        let source = collect_summary_source(
            &editor.session.course,
            &slide_id,
            scope,
            MAX_SUMMARY_INPUT_CHARS,
        );
        if source.trim().is_empty() {
            editor.ui.ai_write.summary.error =
                Some(crate::tl!("No text found to summarize.").to_owned());
        } else {
            let scope_label = match scope {
                SummaryScope::ThisScene => "this scene",
                SummaryScope::WholeCourse => "the whole course",
            };
            let lang = course_language(editor);
            let request = summary_request(&source, scope_label, lang.as_deref());
            let state = &mut editor.ui.ai_write.summary;
            state.running = true;
            state.error = None;
            state.course_epoch = editor.course_epoch;
            requests.push(EditorRequest::AiChat {
                purpose: AiPurpose::WriteSummary,
                request,
            });
        }
    }
    if insert {
        try_summary_from_dialog(editor);
    } else if close {
        if editor.ui.ai_write.summary.running {
            requests.push(EditorRequest::CancelAi(AiPurpose::WriteSummary));
        }
        editor.ui.ai_write.summary.running = false;
        editor.ui.ai_write.summary.open = false;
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
            caps: None,
            underline_style: None,
            underline_color: None,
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

    fn ready_config() -> coursecraft_ai::AiConfig {
        coursecraft_ai::AiConfig {
            base_url: "http://localhost:1234/v1".to_string(),
            model: "test-model".to_string(),
            api_key: String::new(),
            speech_to_text_model: "whisper-1".to_string(),
            text_to_speech_model: "tts-1".to_string(),
            voice: "alloy".to_string(),
        }
    }

    #[test]
    fn m43_s6_write_reply_over_4096_bytes_is_capped_and_applies_cleanly() {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);
        let slide_id = h.editor.selection.slide.clone();

        for payload in ["a".repeat(5_000), "あ".repeat(2_000)] {
            assert!(payload.len() > MAX_ENGINE_TEXT_BYTES);

            // Insert Text reply over 4,096 bytes is capped on a UTF-8 boundary and applies cleanly.
            h.editor.ui.ai_write.insert.open = true;
            h.editor.ui.ai_write.insert.slide_id = slide_id.clone();
            h.editor.ui.ai_write.insert.running = true;
            h.editor.ui.ai_write.insert.course_epoch = h.editor.course_epoch;
            h.editor.set_ai_result(
                AiPurpose::WriteInsertText,
                Ok(ChatReply {
                    text: payload.clone(),
                    truncated: false,
                }),
            );
            assert!(h.editor.ui.ai_write.insert.has_reply);
            assert!(h.editor.ui.ai_write.insert.truncated);
            assert!(h.editor.ui.ai_write.insert.reply.len() <= MAX_ENGINE_TEXT_BYTES);
            let capped_insert = h.editor.ui.ai_write.insert.reply.clone();
            assert!(apply_insert_text(&mut h.editor, &slide_id, &capped_insert));

            // Subsequent text.set on the inserted object must succeed.
            let obj_id = h.editor.selection.object.clone().expect("inserted object");
            assert!(
                h.editor
                    .run(
                        "text.set",
                        json!({
                            "slide": slide_id,
                            "object": obj_id,
                            "text": capped_insert,
                        }),
                    )
                    .is_some()
            );

            // Edit Text reply over 4,096 bytes is capped on a UTF-8 boundary and applies cleanly.
            let target = EditTextTarget {
                slide: slide_id.clone(),
                object: obj_id,
                cell: None,
                is_button: false,
                old_plain: "Before".to_string(),
                old_runs: Vec::new(),
                old_paragraphs: Vec::new(),
            };
            h.editor.ui.ai_write.edit.open = true;
            h.editor.ui.ai_write.edit.target = Some(target.clone());
            h.editor.ui.ai_write.edit.running = true;
            h.editor.ui.ai_write.edit.course_epoch = h.editor.course_epoch;
            h.editor.set_ai_result(
                AiPurpose::WriteEditText,
                Ok(ChatReply {
                    text: payload,
                    truncated: false,
                }),
            );
            assert!(h.editor.ui.ai_write.edit.has_reply);
            assert!(h.editor.ui.ai_write.edit.truncated);
            assert!(h.editor.ui.ai_write.edit.reply.len() <= MAX_ENGINE_TEXT_BYTES);
            let capped_edit = h.editor.ui.ai_write.edit.reply.clone();
            assert!(apply_edit_text(&mut h.editor, &target, &capped_edit));
        }

        // Manually pasted >4,096-byte text is rejected and surfaces an error in both dialogs.
        let manual_oversized = "x".repeat(MAX_ENGINE_TEXT_BYTES + 1);
        assert!(!apply_insert_text(
            &mut h.editor,
            &slide_id,
            &manual_oversized
        ));
        h.editor.ui.ai_write.insert.open = true;
        h.editor.ui.ai_write.insert.slide_id = slide_id.clone();
        h.editor.ui.ai_write.insert.reply = manual_oversized.clone();
        h.editor.ui.ai_write.insert.error = None;
        try_insert_text_from_dialog(&mut h.editor);
        assert!(h.editor.ui.ai_write.insert.open);
        assert!(h.editor.ui.ai_write.insert.error.is_some());

        let missing_target = EditTextTarget {
            slide: slide_id,
            object: "missing_obj".to_string(),
            cell: None,
            is_button: false,
            old_plain: "Before".to_string(),
            old_runs: Vec::new(),
            old_paragraphs: Vec::new(),
        };
        assert!(!apply_edit_text(
            &mut h.editor,
            &missing_target,
            &manual_oversized
        ));
        h.editor.ui.ai_write.edit.open = true;
        h.editor.ui.ai_write.edit.target = Some(missing_target);
        h.editor.ui.ai_write.edit.reply = "Short update".to_string();
        h.editor.ui.ai_write.edit.error = None;
        try_edit_text_from_dialog(&mut h.editor);
        assert!(h.editor.ui.ai_write.edit.open);
        assert!(h.editor.ui.ai_write.edit.error.is_some());
    }

    #[test]
    fn m43_s6_edit_text_reads_live_inline_edit_buffer_over_stale_runs() {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);
        h.editor.set_ai_config(Some(ready_config()));
        assert!(h.editor.ai_ready());

        let slide_id = h.editor.selection.slide.clone();
        assert!(apply_insert_text(&mut h.editor, &slide_id, "Original"));
        let obj_id = h.editor.selection.object.clone().expect("text object");
        assert!(
            h.editor
                .run(
                    "text.set",
                    json!({
                        "slide": slide_id,
                        "object": obj_id,
                        "text": "Original",
                        "runs": [make_run("Original", true, 24.0)],
                    }),
                )
                .is_some()
        );

        h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
            slide: slide_id,
            object: obj_id,
            buffer: "Live edited text".to_string(),
            original: "Original".to_string(),
            is_button: false,
            is_shape: false,
            cell: None,
            just_entered: false,
            live_runs: Vec::new(),
            live_paragraphs: Vec::new(),
            last_revision: h.editor.session.revision,
            state_name: None,
            extra_id: None,
        });

        open_edit_text(&mut h.editor);
        assert!(h.editor.ui.ai_write.edit.open);
        assert_eq!(
            h.editor
                .ui
                .ai_write
                .edit
                .target
                .as_ref()
                .expect("edit target")
                .old_plain,
            "Live edited text"
        );
    }

    #[test]
    fn m43_s6_reopening_while_running_cancels_or_preserves_inflight_request() {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);
        h.editor.set_ai_config(Some(ready_config()));
        assert!(h.editor.ai_ready());

        // Re-opening Insert Text while running cancels the in-flight request.
        h.editor.pending_requests.clear();
        h.editor.ui.ai_write.insert.running = true;
        open_insert_text(&mut h.editor);
        assert!(h.editor.ui.ai_write.insert.open);
        assert!(!h.editor.ui.ai_write.insert.running);
        assert!(
            h.editor
                .pending_requests
                .iter()
                .any(|r| matches!(r, EditorRequest::CancelAi(AiPurpose::WriteInsertText)))
        );

        // Re-opening Edit Text while running cancels the in-flight request.
        let slide_id = h.editor.selection.slide.clone();
        assert!(apply_insert_text(&mut h.editor, &slide_id, "Editable text"));
        h.editor.pending_requests.clear();
        h.editor.ui.ai_write.edit.running = true;
        open_edit_text(&mut h.editor);
        assert!(h.editor.ui.ai_write.edit.open);
        assert!(!h.editor.ui.ai_write.edit.running);
        assert!(
            h.editor
                .pending_requests
                .iter()
                .any(|r| matches!(r, EditorRequest::CancelAi(AiPurpose::WriteEditText)))
        );
    }

    #[test]
    fn m43_s6_ribbon_availability_and_cross_slide_insert_edge_cases() {
        use crate::ribbon::availability;
        use crate::ribbon::spec::{Action, UiAction};

        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);
        h.editor.set_ai_config(Some(ready_config()));
        let slide_id = h.editor.selection.slide.clone();

        // Story view disables Insert Text in ribbon and blocks open_insert_text.
        h.editor.ui.story_view = true;
        assert!(availability(&h.editor, Action::Ui(UiAction::AiInsertText), None).is_err());
        open_insert_text(&mut h.editor);
        assert!(!h.editor.ui.ai_write.insert.open);
        h.editor.ui.story_view = false;

        // Empty course with zero slides disables Insert Text.
        let mut empty_course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        empty_course.scenes.clear();
        let empty = TestHarness::new(empty_course);
        assert!(availability(&empty.editor, Action::Ui(UiAction::AiInsertText), None).is_err());

        // Cross-slide insert clears stale selection.layer from the previous slide.
        let other_slide = h
            .editor
            .session
            .course
            .slides()
            .find(|s| s.id != slide_id)
            .map(|s| s.id.clone())
            .unwrap_or_else(|| "other_slide".to_string());
        h.editor.selection.slide = other_slide;
        h.editor.selection.layer = Some("layer1".to_string());
        assert!(apply_insert_text(&mut h.editor, &slide_id, "Hello"));
        assert_eq!(h.editor.selection.slide, slide_id);
        assert!(h.editor.selection.layer.is_none());

        // AiEditText disabled tooltip is translated only once (no double ⟦⟦…⟧⟧).
        h.editor.selection.object = None;
        h.editor.selection.also.clear();
        struct RestoreEn;
        impl Drop for RestoreEn {
            fn drop(&mut self) {
                crate::i18n::set_current(crate::i18n::Lang::EN);
            }
        }
        let _restore = RestoreEn;
        crate::i18n::set_current(crate::i18n::Lang::PSEUDO);
        assert_eq!(
            availability(&h.editor, Action::Ui(UiAction::AiEditText), None),
            Err("⟦Select a text box or shape with text first⟧".to_string())
        );
    }

    #[test]
    fn m43_s7_collect_summary_source_respects_scope_includes_notes_and_caps_length() {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);

        // Add a second scene with its own slide and notes.
        let scene2_id = h
            .editor
            .run("scene.add", json!({ "title": "Scene Two" }))
            .expect("scene.add")["id"]
            .as_str()
            .expect("scene2 id")
            .to_string();
        let scene2_slide_id = h
            .editor
            .run(
                "slide.add",
                json!({ "scene": scene2_id, "title": "Second Scene Slide" }),
            )
            .expect("slide.add")["id"]
            .as_str()
            .expect("slide id")
            .to_string();
        assert!(apply_insert_text(
            &mut h.editor,
            &scene2_slide_id,
            "Scene two body text"
        ));
        assert!(
            h.editor
                .run(
                    "slide.update",
                    json!({ "slide": scene2_slide_id, "notes": "Scene two speaker notes" }),
                )
                .is_some()
        );

        let first_slide_id = h.editor.session.course.scenes[0].slides[0].id.clone();
        assert!(apply_insert_text(
            &mut h.editor,
            &first_slide_id,
            "Scene one body text"
        ));
        assert!(
            h.editor
                .run(
                    "slide.update",
                    json!({ "slide": first_slide_id, "notes": "Scene one speaker notes" }),
                )
                .is_some()
        );

        let this_scene = collect_summary_source(
            &h.editor.session.course,
            &first_slide_id,
            SummaryScope::ThisScene,
            MAX_SUMMARY_INPUT_CHARS,
        );
        assert!(this_scene.contains("Scene one body text"));
        assert!(this_scene.contains("Notes: Scene one speaker notes"));
        assert!(!this_scene.contains("Scene two body text"));
        assert!(!this_scene.contains("Scene two speaker notes"));

        let whole_course = collect_summary_source(
            &h.editor.session.course,
            &first_slide_id,
            SummaryScope::WholeCourse,
            MAX_SUMMARY_INPUT_CHARS,
        );
        assert!(whole_course.contains("Scene one body text"));
        assert!(whole_course.contains("Notes: Scene one speaker notes"));
        assert!(whole_course.contains("Scene two body text"));
        assert!(whole_course.contains("Notes: Scene two speaker notes"));

        let capped = collect_summary_source(
            &h.editor.session.course,
            &first_slide_id,
            SummaryScope::WholeCourse,
            40,
        );
        assert_eq!(capped.chars().count(), 40);
    }

    #[test]
    fn m43_s7_summary_insert_adds_bullet_slide_in_one_undo_step() {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);
        h.editor.set_ai_config(Some(ready_config()));
        let slides_before = h.editor.session.course.slides().count();

        open_summary(&mut h.editor);
        assert!(h.editor.ui.ai_write.summary.open);
        h.editor.ui.ai_write.summary.running = true;
        h.editor.ui.ai_write.summary.course_epoch = h.editor.course_epoch;

        h.editor.set_ai_result(
            AiPurpose::WriteSummary,
            Ok(ChatReply {
                text: "- Point one\n- Point two".to_string(),
                truncated: false,
            }),
        );
        assert!(h.editor.ui.ai_write.summary.has_reply);
        assert_eq!(
            h.editor.ui.ai_write.summary.reply_text,
            "Point one\nPoint two"
        );

        try_summary_from_dialog(&mut h.editor);
        assert!(!h.editor.ui.ai_write.summary.open);
        assert_eq!(h.editor.session.course.slides().count(), slides_before + 1);

        let new_slide_id = h.editor.selection.slide.clone();
        let summary_slide = h
            .editor
            .session
            .course
            .slide(&new_slide_id)
            .expect("summary slide");
        assert_eq!(summary_slide.title, "Summary");
        assert_eq!(summary_slide.objects.len(), 2);

        match &summary_slide.objects[0].kind {
            ObjectKind::Text { text, style, .. } => {
                assert_eq!(text, "Summary");
                assert_eq!(
                    style.font,
                    h.editor.session.course.theme.heading_font_or_body()
                );
                assert!((style.size - 36.0).abs() < f32::EPSILON);
            }
            other => panic!("expected title Text object, got {other:?}"),
        }

        match &summary_slide.objects[1].kind {
            ObjectKind::Text {
                text,
                style,
                paragraphs,
                ..
            } => {
                assert_eq!(text, "Point one\nPoint two");
                assert_eq!(style.font, h.editor.session.course.theme.font);
                assert!((style.size - 20.0).abs() < f32::EPSILON);
                assert_eq!(paragraphs.len(), 2);
                assert!(paragraphs.iter().all(|p| p.list == ListKind::Bullet));
            }
            other => panic!("expected bullets Text object, got {other:?}"),
        }

        assert!(h.editor.session.undo().is_ok());
        assert_eq!(h.editor.session.course.slides().count(), slides_before);
        assert!(h.editor.session.course.slide(&new_slide_id).is_none());
    }

    #[test]
    fn m43_s7_summary_handles_empty_or_bad_reply_without_mutating() {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);
        h.editor.set_ai_config(Some(ready_config()));

        let rev_before = h.editor.session.revision;
        let slides_before = h.editor.session.course.slides().count();
        let slide_id = h.editor.selection.slide.clone();

        open_summary(&mut h.editor);
        h.editor.ui.ai_write.summary.running = true;
        h.editor.ui.ai_write.summary.course_epoch = h.editor.course_epoch;
        h.editor.set_ai_result(
            AiPurpose::WriteSummary,
            Ok(ChatReply {
                text: "   \n- \n  ".to_string(),
                truncated: false,
            }),
        );
        assert!(!h.editor.ui.ai_write.summary.has_reply);
        assert!(h.editor.ui.ai_write.summary.error.is_some());
        assert_eq!(h.editor.session.revision, rev_before);
        assert_eq!(h.editor.session.course.slides().count(), slides_before);

        h.editor.ui.ai_write.summary.running = true;
        h.editor
            .set_ai_result(AiPurpose::WriteSummary, Err("timeout".to_string()));
        assert!(!h.editor.ui.ai_write.summary.has_reply);
        assert_eq!(
            h.editor.ui.ai_write.summary.error.as_deref(),
            Some("timeout")
        );
        assert_eq!(h.editor.session.revision, rev_before);

        assert!(!apply_summary_slide(
            &mut h.editor,
            &slide_id,
            SummaryScope::ThisScene,
            "   \n  "
        ));
        let oversized = "x".repeat(MAX_ENGINE_TEXT_BYTES + 1);
        assert!(!apply_summary_slide(
            &mut h.editor,
            &slide_id,
            SummaryScope::ThisScene,
            &oversized
        ));
        assert_eq!(h.editor.session.revision, rev_before);
        assert_eq!(h.editor.session.course.slides().count(), slides_before);
    }

    #[test]
    fn m43_s7_summary_insert_after_ignores_non_scene_slides_and_respects_scope() {
        let mut course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let template_slide = course.scenes[0].slides[0].clone();

        let mut master = template_slide.clone();
        master.id = "master_summary_test".to_string();
        master.title = "Master Layout".to_string();
        course.masters.push(master);

        let mut bank_slide = template_slide;
        bank_slide.id = "bank_summary_test".to_string();
        bank_slide.title = "Bank Question".to_string();
        course.banks.push(coursecraft_course::QuestionBank {
            id: "bank_1".to_string(),
            title: "Bank One".to_string(),
            slides: vec![bank_slide],
        });

        let mut h = TestHarness::new(course);
        let scene2_id = h
            .editor
            .run("scene.add", json!({ "title": "Scene Two" }))
            .expect("scene.add")["id"]
            .as_str()
            .expect("scene2 id")
            .to_string();
        let scene2_first = h
            .editor
            .run(
                "slide.add",
                json!({ "scene": scene2_id, "title": "Scene Two First" }),
            )
            .expect("slide.add")["id"]
            .as_str()
            .expect("slide id")
            .to_string();
        let scene2_last = h
            .editor
            .run(
                "slide.add",
                json!({ "scene": scene2_id, "title": "Scene Two Last" }),
            )
            .expect("slide.add")["id"]
            .as_str()
            .expect("slide id")
            .to_string();
        assert_ne!(scene2_first, scene2_last);

        let scene1_first = h.editor.session.course.scenes[0].slides[0].id.clone();
        let scene1_last = h.editor.session.course.scenes[0]
            .slides
            .last()
            .expect("scene1 last")
            .id
            .clone();
        assert_ne!(scene1_first, scene1_last);

        // ThisScene anchors at the end of the current scene, not on an earlier slide.
        assert_eq!(
            summary_insert_after(
                &h.editor.session.course,
                &scene1_first,
                SummaryScope::ThisScene
            ),
            Some(scene1_last)
        );
        // WholeCourse anchors on a scene slide when current_slide is a scene slide.
        assert_eq!(
            summary_insert_after(
                &h.editor.session.course,
                &scene1_first,
                SummaryScope::WholeCourse
            ),
            Some(scene1_first)
        );
        // WholeCourse ignores slide masters, question-bank slides, and missing IDs,
        // falling back to the last slide of the last scene.
        assert_eq!(
            summary_insert_after(
                &h.editor.session.course,
                "master_summary_test",
                SummaryScope::WholeCourse
            ),
            Some(scene2_last.clone())
        );
        assert_eq!(
            summary_insert_after(
                &h.editor.session.course,
                "bank_summary_test",
                SummaryScope::WholeCourse
            ),
            Some(scene2_last.clone())
        );
        assert_eq!(
            summary_insert_after(
                &h.editor.session.course,
                "missing_slide_id",
                SummaryScope::WholeCourse
            ),
            Some(scene2_last.clone())
        );

        // Applying a WholeCourse summary while in master_view succeeds, exits master_view,
        // and inserts the Summary slide after the last slide of the last scene.
        h.editor.ui.master_view = true;
        h.editor.selection.slide = "master_summary_test".to_string();
        assert!(apply_summary_slide(
            &mut h.editor,
            "master_summary_test",
            SummaryScope::WholeCourse,
            "Key point one\nKey point two"
        ));
        assert!(!h.editor.ui.master_view);
        let new_slide_id = h.editor.selection.slide.clone();
        let last_scene_slides = &h
            .editor
            .session
            .course
            .scenes
            .last()
            .expect("last scene")
            .slides;
        let last_pos = last_scene_slides
            .iter()
            .position(|s| s.id == new_slide_id)
            .expect("summary slide in last scene");
        assert_eq!(last_pos, last_scene_slides.len() - 1);
        assert_eq!(last_scene_slides[last_pos - 1].id, scene2_last);
    }

    #[test]
    fn m43_s7_summary_reply_over_4096_bytes_is_capped_and_applies_cleanly() {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);
        h.editor.set_ai_config(Some(ready_config()));

        let ascii_payload = (0..10)
            .map(|_| format!("- {}", "a".repeat(450)))
            .collect::<Vec<_>>()
            .join("\n");
        let utf8_payload = (0..10)
            .map(|_| format!("- {}", "あ".repeat(200)))
            .collect::<Vec<_>>()
            .join("\n");

        for payload in [ascii_payload, utf8_payload] {
            assert!(payload.len() > MAX_ENGINE_TEXT_BYTES);

            open_summary(&mut h.editor);
            h.editor.ui.ai_write.summary.running = true;
            h.editor.ui.ai_write.summary.course_epoch = h.editor.course_epoch;
            h.editor.set_ai_result(
                AiPurpose::WriteSummary,
                Ok(ChatReply {
                    text: payload,
                    truncated: false,
                }),
            );
            assert!(h.editor.ui.ai_write.summary.has_reply);
            assert!(h.editor.ui.ai_write.summary.truncated);
            assert!(!h.editor.ui.ai_write.summary.reply_text.is_empty());
            assert!(h.editor.ui.ai_write.summary.reply_text.len() <= MAX_ENGINE_TEXT_BYTES);

            try_summary_from_dialog(&mut h.editor);
            assert!(!h.editor.ui.ai_write.summary.open);
            assert!(h.editor.ui.ai_write.summary.error.is_none());

            let new_slide_id = h.editor.selection.slide.clone();
            let (body_obj_id, body_text) = {
                let slide = h
                    .editor
                    .session
                    .course
                    .slide(&new_slide_id)
                    .expect("summary slide");
                let body = &slide.objects[1];
                let text = match &body.kind {
                    ObjectKind::Text { text, .. } => text.clone(),
                    other => panic!("expected body Text object, got {other:?}"),
                };
                (body.id.clone(), text)
            };
            assert!(body_text.len() <= MAX_ENGINE_TEXT_BYTES);
            assert!(
                h.editor
                    .run(
                        "text.set",
                        json!({
                            "slide": new_slide_id,
                            "object": body_obj_id,
                            "text": body_text,
                        }),
                    )
                    .is_some()
            );
        }

        // Whitespace-padded bullets whose raw trimmed length exceeds 4096 bytes
        // but normalized length fits <= 4096 bytes apply cleanly (and don't misreport
        // a length error if apply fails for another reason).
        open_summary(&mut h.editor);
        let padded = format!("Point one\n{}Point two", " ".repeat(4_200));
        assert!(padded.trim().len() > MAX_ENGINE_TEXT_BYTES);
        h.editor.ui.ai_write.summary.has_reply = true;
        h.editor.ui.ai_write.summary.reply_text = padded.clone();
        try_summary_from_dialog(&mut h.editor);
        assert!(!h.editor.ui.ai_write.summary.open);
        assert!(h.editor.ui.ai_write.summary.error.is_none());

        let mut empty_course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        empty_course.scenes.clear();
        let mut empty_h = TestHarness::new(empty_course);
        empty_h.editor.ui.ai_write.summary.open = true;
        empty_h.editor.ui.ai_write.summary.has_reply = true;
        empty_h.editor.ui.ai_write.summary.reply_text = padded;
        try_summary_from_dialog(&mut empty_h.editor);
        assert!(empty_h.editor.ui.ai_write.summary.open);
        assert!(
            empty_h
                .editor
                .ui
                .ai_write
                .summary
                .error
                .as_deref()
                .is_some_and(|e| !e.contains("too long")),
            "expected non-length error, got {:?}",
            empty_h.editor.ui.ai_write.summary.error
        );

        // Normalized bullets exceeding 4096 bytes fail and surface the length error.
        open_summary(&mut h.editor);
        h.editor.ui.ai_write.summary.has_reply = true;
        h.editor.ui.ai_write.summary.reply_text = "x".repeat(MAX_ENGINE_TEXT_BYTES + 1);
        try_summary_from_dialog(&mut h.editor);
        assert!(h.editor.ui.ai_write.summary.open);
        assert_eq!(
            h.editor.ui.ai_write.summary.error.as_deref(),
            Some("Summary text is too long (maximum 4,096 bytes). Shorten it before inserting.")
        );
    }
}
