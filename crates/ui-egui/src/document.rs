//! Course from a document: paste text or choose a `.docx`, `.txt` or `.md`,
//! ask the configured endpoint for an outline, then review it in the same
//! window a pasted outline uses.
//!
//! Nothing here sends a request or touches the course. It builds the request
//! through `coursecraft_ai`, dispatches `EditorRequest::AiChat` with
//! `AiPurpose::Outline`, and puts the answer into `outline_text` for review.
//! Only `course.import_outline` changes the course, when the author presses
//! `Add slides` there.

use crate::dialog::Dialog;
use coursecraft_ai::{
    ChatReply, MAX_DOCUMENT_CHARS, MAX_DOCUMENT_PARTS, OutlineOptions, endpoint_host,
    endpoint_is_local, merge_outline_parts, outline_part_request, split_document, strip_code_fence,
};
use coursecraft_render::{SIZE_BODY, SIZE_SMALL, palette};
use egui::{Id, Key, Modifiers, RichText, ScrollArea, TextEdit};

use crate::{AiPurpose, Editor, EditorRequest};

/// Warning shown when the endpoint hit its answer limit.
pub const TRUNCATED_ANSWER: &str = "The answer was cut off, so the last slides may be missing.";

/// Warning shown when the document exceeds the maximum number of parts.
pub const OVER_PART_LIMIT: &str =
    "This document is over 20 parts; only the first 20 parts will be sent.";

/// What the Generate row is showing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum DocumentRequestState {
    /// Nothing is running.
    #[default]
    Idle,
    /// A request is in flight.
    Running,
    /// The last request failed; the text is kept so the author can retry.
    Failed(String),
}

/// Transient state for the Course from Document window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentDialogState {
    /// Whether the window is open.
    pub open: bool,
    /// The text that will be sent.
    pub text: String,
    /// Optional slide count, as typed (blank means no target).
    pub slides: String,
    /// Whether to ask for quiz questions.
    pub questions: bool,
    /// Request status.
    pub state: DocumentRequestState,
    /// Put the caret in the text field on the next frame.
    pub focus: bool,
    /// Whether this build can open a file picker.
    pub file_available: bool,
    /// Document parts for the active multi-part run.
    pub parts: Vec<String>,
    /// Zero-based index of the part currently in flight.
    pub part_index: usize,
    /// Collected replies for completed parts in the active run.
    pub replies: Vec<String>,
    /// True if any part's reply was truncated at `max_tokens`.
    pub any_truncated: bool,
    /// Options captured when the current run started.
    pub run_options: OutlineOptions,
}

impl Default for DocumentDialogState {
    fn default() -> Self {
        Self {
            open: false,
            text: String::new(),
            slides: String::new(),
            questions: true,
            state: DocumentRequestState::Idle,
            focus: false,
            file_available: true,
            parts: Vec::new(),
            part_index: 0,
            replies: Vec::new(),
            any_truncated: false,
            run_options: OutlineOptions::default(),
        }
    }
}

impl DocumentDialogState {
    /// True while a request is in flight.
    #[must_use]
    pub fn is_running(&self) -> bool {
        matches!(self.state, DocumentRequestState::Running)
    }

    fn clear_run(&mut self) {
        self.parts.clear();
        self.part_index = 0;
        self.replies.clear();
        self.any_truncated = false;
    }
}

impl Editor {
    /// Open the Course from Document window.
    pub fn open_document_dialog(&mut self) {
        if !self.ui.document.open {
            self.ui.document = DocumentDialogState {
                open: true,
                ..DocumentDialogState::default()
            };
        }
        self.ui.document.focus = true;
    }

    /// Replace the document text (a chosen file, or a test).
    pub fn set_document_text(&mut self, text: impl Into<String>) {
        self.ui.document.text = text.into();
        self.ui.document.state = DocumentRequestState::Idle;
    }

    /// Show a file-reading error in the window, keeping the text as it was.
    pub fn set_document_error(&mut self, message: impl Into<String>) {
        self.ui.document.state = DocumentRequestState::Failed(message.into());
    }
}

/// Close the window, cancelling a running request.
fn close(editor: &mut Editor, requests: &mut Vec<EditorRequest>) {
    if editor.ui.document.is_running() {
        requests.push(EditorRequest::CancelAi(AiPurpose::Outline));
    }
    editor.ui.document.clear_run();
    editor.ui.document.state = DocumentRequestState::Idle;
    editor.ui.document.open = false;
    editor.ui.document.focus = false;
}

/// Close the window when Escape is pressed, before the canvas sees the key.
pub fn consume_escape(editor: &mut Editor, ctx: &egui::Context) {
    if editor.ui.document.open
        && !egui::Popup::is_any_open(ctx)
        && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
    {
        let mut requests = Vec::new();
        close(editor, &mut requests);
        editor.pending_requests.append(&mut requests);
    }
}

/// Hand a finished outline request back to this window.
///
/// A result only lands while this window is running the request, so a late or
/// misrouted answer changes nothing. For multi-part documents, each reply is
/// collected and the next part is requested until all parts finish. A good
/// answer opens `Slides from Outline` with the merged text; the course is
/// untouched until the author adds it.
pub fn set_result(editor: &mut Editor, result: Result<ChatReply, String>) {
    if !editor.ui.document.is_running() {
        return;
    }
    match result {
        Ok(reply) => {
            let total = editor.ui.document.parts.len().max(1);
            editor.ui.document.any_truncated |= reply.truncated;
            editor
                .ui
                .document
                .replies
                .push(strip_code_fence(&reply.text).to_owned());
            let next_index = editor.ui.document.part_index + 1;
            if next_index < total {
                editor.ui.document.part_index = next_index;
                let request = outline_part_request(
                    &editor.ui.document.parts[next_index],
                    next_index + 1,
                    total,
                    &editor.ui.document.run_options,
                );
                editor.pending_requests.push(EditorRequest::AiChat {
                    purpose: AiPurpose::Outline,
                    request,
                });
            } else {
                let text = merge_outline_parts(&editor.ui.document.replies);
                let truncated = editor.ui.document.any_truncated;
                editor.ui.document.clear_run();
                editor.ui.document.state = DocumentRequestState::Idle;
                editor.ui.document.open = false;
                editor.ui.document.focus = false;
                editor.ui.outline_text = text;
                editor.ui.outline_warning = truncated.then(|| TRUNCATED_ANSWER.to_string());
                editor.ui.outline_focus = true;
                editor.ui.outline_last_first_slide = None;
                editor.ui.show_outline_dialog = true;
            }
        }
        Err(message) => {
            editor.ui.document.clear_run();
            editor.ui.document.state = DocumentRequestState::Failed(message);
        }
    }
}

/// Forget a running request after the author cancelled it.
pub fn set_cancelled(editor: &mut Editor) {
    if editor.ui.document.is_running() {
        editor.ui.document.clear_run();
        editor.ui.document.state = DocumentRequestState::Idle;
    }
}

/// The optional slide target, clamped to the window's 1–100 range.
#[must_use]
pub fn requested_slides(input: &str) -> Option<u32> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<u32>().ok().map(|n| n.clamp(1, 100))
}

fn character_count(text: &str) -> usize {
    text.chars().count()
}

fn count_label(count: usize) -> String {
    if count == 1 {
        "1 character".to_string()
    } else {
        format!("{count} characters")
    }
}

fn consent_line(editor: &Editor) -> String {
    if let Some(destination) = crate::ai_settings::agent_destination(editor.ui.ai.source) {
        return format!("This sends the text above to {destination}.");
    }
    let host = endpoint_host(&editor.ui.ai.config);
    let local = endpoint_is_local(&editor.ui.ai.config);
    match host {
        Some(host) if local => {
            format!("This sends the text above to {host}, on this computer.")
        }
        Some(host) => format!("This sends the text above to {host}."),
        None => "This sends the text above to the AI endpoint.".to_string(),
    }
}

fn start_request(editor: &mut Editor, requests: &mut Vec<EditorRequest>) {
    if editor.ui.document.text.trim().is_empty() || editor.ui.document.is_running() {
        return;
    }
    let options = OutlineOptions {
        slides: requested_slides(&editor.ui.document.slides),
        questions: editor.ui.document.questions,
    };
    let mut parts = split_document(&editor.ui.document.text);
    parts.truncate(MAX_DOCUMENT_PARTS);
    let total = parts.len();
    let request = outline_part_request(&parts[0], 1, total, &options);
    editor.ui.document.parts = parts;
    editor.ui.document.part_index = 0;
    editor.ui.document.replies.clear();
    editor.ui.document.any_truncated = false;
    editor.ui.document.run_options = options;
    editor.ui.document.state = DocumentRequestState::Running;
    requests.push(EditorRequest::AiChat {
        purpose: AiPurpose::Outline,
        request,
    });
}

/// Draw the window when it is open.
pub fn show_document_dialog(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.ui.document.open {
        return;
    }

    let max_height = crate::dialog::dialog_area(ctx).height().max(260.0);
    let ready = editor.ai_ready();
    let consent = consent_line(editor);
    let count = character_count(&editor.ui.document.text);

    let mut open = true;
    let mut close_clicked = false;
    let mut generate = false;
    let mut cancel = false;
    let mut choose_file = false;
    let mut open_settings = false;

    Dialog::new(crate::tl!("Course from document"), Id::unique(("course_from_document_dialog", 0_u64)))
        .width(640.0)
        .open(&mut open)
        .resizable(true)
        .show_with_footer(ctx, |dialog| {
            let p = palette(ctx);
            dialog.body(|ui| {
                ui.set_max_width(640.0);
                if !ready {
                    if crate::ai_settings::show_ai_not_ready(
                        ui,
                        crate::tl!(
                            "AI isn't set up yet. CourseCraft can turn a document into a course once an AI is set up in AI settings."
                        ),
                    ) {
                        open_settings = true;
                    }
                    return;
                }

                ui.label(
                    RichText::new(crate::tl!(
                        "Paste the document, or choose a .docx, .txt or .md file. You'll review the outline before anything is added to the course."
                    ))
                    .size(SIZE_SMALL)
                    .color(p.text_secondary),
                );
                ui.add_space(6.0);

                let field_height = (max_height - 330.0).clamp(140.0, 380.0);
                let response = ScrollArea::vertical()
                    .id_salt("document_dialog_source_scroll")
                    .max_height(field_height)
                    .min_scrolled_height(field_height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.add(
                            TextEdit::multiline(&mut editor.ui.document.text)
                                .id_salt("document_dialog_source")
                                .hint_text(crate::tl!("Paste your document here"))
                                .desired_width(f32::INFINITY)
                                .desired_rows(14),
                        )
                    })
                    .inner;
                if editor.ui.document.focus {
                    response.request_focus();
                    editor.ui.document.focus = false;
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(count_label(count))
                            .size(SIZE_SMALL)
                            .color(p.text_tertiary),
                    );
                    if editor.ui.document.file_available {
                        if ui.button(crate::tl!("Choose file…")).clicked() {
                            choose_file = true;
                        }
                        ui.label(
                            RichText::new(crate::tl!(".docx, .txt or .md"))
                                .size(SIZE_SMALL)
                                .color(p.text_tertiary),
                        );
                    } else {
                        ui.label(
                            RichText::new(crate::tl!("Paste only in the browser."))
                                .size(SIZE_SMALL)
                                .color(p.text_tertiary),
                        );
                    }
                });
                if count > MAX_DOCUMENT_CHARS {
                    let part_count = split_document(&editor.ui.document.text).len();
                    if part_count > MAX_DOCUMENT_PARTS {
                        ui.label(
                            RichText::new(crate::tl!(OVER_PART_LIMIT))
                                .size(SIZE_SMALL)
                                .color(p.warning),
                        );
                    } else if part_count > 1 {
                        ui.label(
                            RichText::new(crate::i18n::translate_with(
                                "Will be sent in {count} parts.",
                                &[("count", &crate::i18n::format_integer(part_count))],
                            ))
                            .size(SIZE_SMALL)
                            .color(p.text_secondary),
                        );
                    }
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(crate::tl!("About how many slides"));
                    ui.add(
                        TextEdit::singleline(&mut editor.ui.document.slides)
                            .id_salt("document_dialog_slides")
                            .hint_text(crate::tl!("Any"))
                            .desired_width(64.0),
                    );
                    ui.label(
                        RichText::new(crate::tl!("optional, 1 to 100"))
                            .size(SIZE_SMALL)
                            .color(p.text_tertiary),
                    );
                });
                ui.checkbox(
                    &mut editor.ui.document.questions,
                    crate::tl!("Include quiz questions"),
                );

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);

                ui.label(
                    RichText::new(consent)
                        .size(SIZE_BODY)
                        .color(p.text_secondary),
                );
                ui.add_space(4.0);

                match &editor.ui.document.state {
                    DocumentRequestState::Running => {
                        let total = editor.ui.document.parts.len();
                        let status = if total > 1 {
                            crate::i18n::translate_with(
                                "Reading part {part} of {total}",
                                &[
                                    (
                                        "part",
                                        &crate::i18n::format_integer(
                                            editor.ui.document.part_index + 1,
                                        ),
                                    ),
                                    ("total", &crate::i18n::format_integer(total)),
                                ],
                            )
                        } else {
                            crate::tl!("Generating…").to_string()
                        };
                        ui.horizontal(|ui| {
                            crate::widgets::spinner(ui);
                            ui.label(status);
                            if ui.button(crate::tl!("Cancel")).clicked() {
                                cancel = true;
                            }
                        });
                    }
                    DocumentRequestState::Failed(message) => {
                        ui.label(RichText::new(message).color(p.danger));
                        ui.add_space(4.0);
                    }
                    DocumentRequestState::Idle => {}
                }
            });
            if !ready {
                dialog.footer(|ui| {
                    if ui.button(crate::tl!("Cancel")).clicked() {
                        close_clicked = true;
                    }
                });
            } else if !editor.ui.document.is_running() {
                dialog.footer(|ui| {
                    ui.horizontal(|ui| {
                        let can_generate = !editor.ui.document.text.trim().is_empty();
                        if crate::primary_button_enabled(
                            ui,
                            crate::tl!("Generate outline"),
                            can_generate,
                            crate::tl!("Paste a document first"),
                        )
                        .clicked()
                        {
                            generate = true;
                        }
                        if ui.button(crate::tl!("Cancel")).clicked() {
                            close_clicked = true;
                        }
                    });
                });
            }

            // Dialog::open handles Escape (popup-first) and sets `open = false`.
        });

    if !open {
        close_clicked = true;
    }

    if open_settings {
        editor.ui.document.open = false;
        editor.ui.document.focus = false;
        editor.open_ai_settings();
        return;
    }
    if choose_file {
        requests.push(EditorRequest::PickDocument);
    }
    if cancel {
        editor.ui.document.clear_run();
        editor.ui.document.state = DocumentRequestState::Idle;
        requests.push(EditorRequest::CancelAi(AiPurpose::Outline));
        return;
    }
    if generate {
        start_request(editor, requests);
        return;
    }
    if close_clicked {
        close(editor, requests);
    }
}
