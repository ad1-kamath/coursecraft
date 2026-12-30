//! Dockable AI chat panel (`Panel::Ai`, `AI › Agents › AI Panel`).
//!
//! Read-only chat helper: keeps a session-capped conversation history,
//! optionally includes the currently selected text or current slide text as
//! `<context>`, and lets the author copy a reply or insert it as a text box on
//! the current slide in one undo step.

use crate::{AiPurpose, Editor, EditorRequest};
use coursecraft_ai::{
    AiSource, ChatReply, MAX_CHAT_CONTEXT_CHARS, PanelTurn, Role, build_panel_chat_request,
    push_capped_turn,
};
use coursecraft_course::{ObjectKind, TextRun};
use coursecraft_render::{SPACE_SM, palette};
use egui::{Button, RichText, ScrollArea, TextEdit};

/// Engine `object.add` text limit (matches `ai_write::MAX_ENGINE_TEXT_BYTES`).
const MAX_ENGINE_TEXT_BYTES: usize = 4096;

/// Session-persistent state for the dockable AI panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiPanelState {
    pub history: Vec<PanelTurn>,
    pub draft: String,
    pub include_context: bool,
    pub running: bool,
    pub error: Option<String>,
}

impl Default for AiPanelState {
    fn default() -> Self {
        Self {
            history: Vec::new(),
            draft: String::new(),
            include_context: true,
            running: false,
            error: None,
        }
    }
}

fn short_source_name(source: AiSource) -> &'static str {
    match source {
        AiSource::ClaudeCode => "Claude Code",
        AiSource::Codex => "Codex",
        AiSource::Endpoint => "Endpoint",
    }
}

fn cap_chars(text: &str, max_chars: usize) -> String {
    match text.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => text.get(..byte_idx).unwrap_or_default().to_owned(),
        None => text.to_owned(),
    }
}

fn cap_utf8_bytes(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    text.get(..end).unwrap_or_default()
}

fn extract_runs_or_text(text: &str, runs: &[TextRun]) -> String {
    if runs.is_empty() {
        text.to_owned()
    } else {
        runs.iter().map(|r| r.text.as_str()).collect()
    }
}

fn extract_object_text(kind: &ObjectKind) -> String {
    match kind {
        ObjectKind::Text { text, runs, .. } => extract_runs_or_text(text, runs),
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => extract_runs_or_text(&shape_text.text, &shape_text.runs),
        ObjectKind::Button { label, .. } => label.clone(),
        _ => String::new(),
    }
}

/// Collect optional context for the AI panel: prefers active inline edit or
/// selected text/shape/button object over the current slide's title and text.
#[must_use]
pub fn collect_panel_context(editor: &Editor) -> Option<(&'static str, String)> {
    if !editor.ui.ai_panel.include_context {
        return None;
    }

    if let Some(edit) = &editor.ui.inline_edit {
        let trimmed = edit.buffer.trim();
        if !trimmed.is_empty() {
            return Some(("selected text", cap_chars(trimmed, MAX_CHAT_CONTEXT_CHARS)));
        }
    }

    if let Some(obj_id) = editor.selection.object.as_deref()
        && let Some(slide) = editor.session.course.slide(&editor.selection.slide)
        && let Some((obj, _)) = slide.object(obj_id)
    {
        let selected_text = extract_object_text(&obj.kind);
        let trimmed = selected_text.trim();
        if !trimmed.is_empty() {
            return Some(("selected text", cap_chars(trimmed, MAX_CHAT_CONTEXT_CHARS)));
        }
    }

    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let mut parts = Vec::new();
    if !slide.title.trim().is_empty() {
        parts.push(slide.title.trim().to_owned());
    }
    for obj in &slide.objects {
        let s = extract_object_text(&obj.kind);
        if !s.trim().is_empty() {
            parts.push(s.trim().to_owned());
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some((
        "current slide",
        cap_chars(&parts.join("\n\n"), MAX_CHAT_CONTEXT_CHARS),
    ))
}

/// Insert an assistant reply onto the current slide as a theme-styled text box
/// in one undo step, selecting the new object.
pub fn insert_reply_as_text_box(editor: &mut Editor, text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || editor.ui.master_view {
        return false;
    }
    let slide_id = editor.selection.slide.clone();
    if editor.session.course.slide(&slide_id).is_none() {
        return false;
    }
    let capped = cap_utf8_bytes(trimmed, MAX_ENGINE_TEXT_BYTES);
    crate::ai_write::apply_insert_text(editor, &slide_id, capped)
}

/// Handle a finished AI chat result for the AI panel.
pub fn set_result(editor: &mut Editor, result: Result<ChatReply, String>) {
    editor.ui.ai_panel.running = false;
    match result {
        Ok(reply) => {
            let trimmed = reply.text.trim();
            if trimmed.is_empty() {
                editor.ui.ai_panel.error =
                    Some(crate::tl!("The AI returned an empty reply.").to_owned());
            } else {
                push_capped_turn(&mut editor.ui.ai_panel.history, Role::Assistant, trimmed);
                editor.ui.ai_panel.error = None;
            }
        }
        Err(message) => {
            editor.ui.ai_panel.error = Some(message);
        }
    }
}

/// Handle cancellation of an in-flight AI panel request.
pub fn set_cancelled(editor: &mut Editor) {
    editor.ui.ai_panel.running = false;
}

/// Send the current draft in `editor.ui.ai_panel`.
pub fn send_draft(editor: &mut Editor) {
    if !editor.ai_ready() || editor.ui.ai_panel.running {
        return;
    }
    let draft = editor.ui.ai_panel.draft.trim().to_owned();
    if draft.is_empty() {
        return;
    }

    push_capped_turn(&mut editor.ui.ai_panel.history, Role::User, &draft);
    editor.ui.ai_panel.draft.clear();
    editor.ui.ai_panel.error = None;

    let context = collect_panel_context(editor);
    let (ctx_label, ctx_text) = match &context {
        Some((label, text)) => (Some(*label), Some(text.as_str())),
        None => (None, None),
    };
    let language = editor
        .session
        .course
        .language
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let request =
        build_panel_chat_request(&editor.ui.ai_panel.history, ctx_label, ctx_text, language);
    editor.ui.ai_panel.running = true;
    editor.request(EditorRequest::AiChat {
        purpose: AiPurpose::AiPanel,
        request,
    });
}

/// Draw the dockable AI chat panel body.
pub fn show(editor: &mut Editor, ui: &mut egui::Ui) {
    egui::Frame::NONE
        .inner_margin(egui::Margin::same(coursecraft_render::PANEL_MARGIN as i8))
        .show(ui, |ui| contents(editor, ui));
}

fn contents(editor: &mut Editor, ui: &mut egui::Ui) {
    let p = palette(ui.ctx());

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(short_source_name(editor.ui.ai.source))
                .strong()
                .color(p.text),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(crate::tl!("Settings")).clicked() {
                editor.open_ai_settings();
            }
            let can_clear =
                !editor.ui.ai_panel.history.is_empty() || editor.ui.ai_panel.error.is_some();
            if ui
                .add_enabled(can_clear, Button::new(crate::tl!("Clear")))
                .on_disabled_hover_text(crate::tl!("Nothing to clear yet"))
                .clicked()
            {
                editor.ui.ai_panel.history.clear();
                editor.ui.ai_panel.error = None;
            }
        });
    });

    ui.add_space(SPACE_SM);
    ui.label(
        RichText::new(crate::tl!(
            "Chat only — this panel never edits your course. Use Connect an AI Agent… for automated edits."
        ))
        .small()
        .color(p.text_secondary),
    );
    ui.add_space(SPACE_SM);

    if !editor.ai_ready() {
        if crate::ai_settings::show_ai_not_ready(
            ui,
            crate::tl!(
                "AI isn't set up yet. CourseCraft can chat with an AI assistant once an AI is set up in AI settings."
            ),
        ) {
            editor.open_ai_settings();
        }
        ui.add_space(SPACE_SM);
    }

    let has_slide = !editor.ui.master_view
        && editor
            .session
            .course
            .slide(&editor.selection.slide)
            .is_some();

    let mut copy_text: Option<String> = None;
    let mut insert_text: Option<String> = None;

    // The composer goes in first, from the bottom of the panel up, and the history
    // takes what is left: a short panel or large text never pushes Send out of
    // sight (BlueRain's report).
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        ui.horizontal(|ui| {
            if editor.ui.ai_panel.running {
                crate::widgets::spinner(ui);
                if ui.button(crate::tl!("Stop")).clicked() {
                    editor.ui.ai_panel.running = false;
                    editor.request(EditorRequest::CancelAi(AiPurpose::AiPanel));
                }
            } else {
                let can_send = editor.ai_ready() && !editor.ui.ai_panel.draft.trim().is_empty();
                if ui
                    .add_enabled(can_send, Button::new(crate::tl!("Send")))
                    .on_disabled_hover_text(if !editor.ai_ready() {
                        crate::tl!("Configure AI in Settings first")
                    } else {
                        crate::tl!("Type a message first")
                    })
                    .clicked()
                {
                    send_draft(editor);
                }
            }
        });
        ui.add_space(SPACE_SM);
        crate::widgets::text_field(
            ui,
            TextEdit::multiline(&mut editor.ui.ai_panel.draft)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .hint_text(crate::tl!("Ask about your course…")),
        );
        ui.add_space(SPACE_SM);
        crate::widgets::checkbox(
            ui,
            &mut editor.ui.ai_panel.include_context,
            crate::tl!("Include current slide or selected text"),
        );
        ui.add_space(SPACE_SM);
        ui.separator();
        if let Some(err) = &editor.ui.ai_panel.error {
            ui.add_space(SPACE_SM);
            ui.label(RichText::new(err).small().color(p.danger));
        }
        ui.add_space(SPACE_SM);

        ui.with_layout(crate::i18n::column_layout(), |ui| {
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt("ai_panel_history")
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    if editor.ui.ai_panel.history.is_empty() {
                        ui.label(
                            RichText::new(crate::tl!(
                                "Ask a question or draft ideas for your slide."
                            ))
                            .color(p.text_secondary),
                        );
                        return;
                    }

                    for (idx, turn) in editor.ui.ai_panel.history.iter().enumerate() {
                        let is_user = matches!(turn.role, Role::User);
                        let fill = if is_user { p.raised } else { p.panel };
                        let role_label = if is_user {
                            crate::tl!("You")
                        } else {
                            crate::tl!("Assistant")
                        };

                        egui::Frame::new()
                            .fill(fill)
                            .stroke(egui::Stroke::new(1.0, p.border))
                            .corner_radius(6.0)
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new(role_label)
                                        .small()
                                        .strong()
                                        .color(p.text_secondary),
                                );
                                ui.add_space(2.0);
                                ui.label(RichText::new(&turn.text).color(p.text));
                                if !is_user {
                                    ui.add_space(SPACE_SM);
                                    ui.horizontal(|ui| {
                                        ui.push_id(idx, |ui| {
                                            if ui.small_button(crate::tl!("Copy")).clicked() {
                                                copy_text = Some(turn.text.clone());
                                            }
                                            if ui
                                                .add_enabled(
                                                    has_slide,
                                                    Button::new(crate::tl!("Insert as Text Box"))
                                                        .small(),
                                                )
                                                .on_disabled_hover_text(crate::tl!(
                                                    "Select a slide to insert text"
                                                ))
                                                .clicked()
                                            {
                                                insert_text = Some(turn.text.clone());
                                            }
                                        });
                                    });
                                }
                            });
                        ui.add_space(SPACE_SM);
                    }
                });
        });
    });

    if let Some(text) = copy_text {
        ui.ctx().copy_text(text);
    }
    if let Some(text) = insert_text
        && !insert_reply_as_text_box(editor, &text)
    {
        editor.ui.ai_panel.error =
            Some(crate::tl!("Could not insert text on this slide.").to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::Panel;
    use crate::panels;
    use crate::ribbon::spec::{self, Action, Item, Menu, UiAction};
    use crate::test_harness::TestHarness;
    use coursecraft_course::Course;

    const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

    fn harness(docked: bool) -> TestHarness {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
        h.editor.ui.dock.enabled = docked;
        h.editor.ui.ribbon.visible = true;
        for _ in 0..3 {
            h.idle_frame();
        }
        h
    }

    /// BlueRain: in a short window with a long chat, Send sat below the panel's edge.
    #[test]
    fn send_stays_inside_a_short_panel_with_a_long_chat() {
        for height in [560.0, 640.0, 720.0] {
            let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
            let mut h = TestHarness::new_with_size(course, (1280.0, height));
            h.editor.ui.dock.enabled = true;
            h.editor.ui.ribbon.visible = true;
            for _ in 0..3 {
                h.idle_frame();
            }
            for i in 0..12 {
                h.editor.ui.ai_panel.history.push(PanelTurn {
                    role: if i % 2 == 0 {
                        Role::User
                    } else {
                        Role::Assistant
                    },
                    text: "A long answer about the course that wraps over several lines \
                           so the chat history is much taller than the panel."
                        .to_owned(),
                });
            }
            h.editor.ui.ai_panel.error = Some("Something went wrong.".to_owned());
            panels::open_at(&mut h.editor, Panel::Ai, Some(panels::Section::AiChat));
            for _ in 0..4 {
                h.idle_frame();
            }
            let panel = h.editor.ui.dock.rect(Panel::Ai).expect("AI panel shown");
            let (send, clip) = h.find_text_clipped("Send").expect("Send drawn");
            assert!(
                panel.contains(send) && clip.contains(send),
                "Send at {send:?} outside panel {panel:?} / clip {clip:?} at height {height}"
            );
            assert!(
                h.find_text("Include current slide or selected text")
                    .is_some()
            );
        }
    }

    #[test]
    fn m43_s10_context_collector_prefers_selected_text_over_slide_text() {
        let mut h = harness(true);
        h.editor.selection = crate::Selection::new("s-intro");
        h.editor.selection.object = None;

        let (label, slide_ctx) =
            collect_panel_context(&h.editor).expect("slide context when no object selected");
        assert_eq!(label, "current slide");
        assert!(!slide_ctx.is_empty());

        h.editor.selection.object = Some("title".to_owned());
        let (label_sel, sel_ctx) =
            collect_panel_context(&h.editor).expect("selected text context when object selected");
        assert_eq!(label_sel, "selected text");
        assert!(sel_ctx.len() <= slide_ctx.len());

        h.editor.ui.ai_panel.include_context = false;
        assert!(collect_panel_context(&h.editor).is_none());
    }

    #[test]
    fn m43_s10_insert_reply_as_text_box_is_one_undo_step() {
        let mut h = harness(true);
        let slide_id = h.editor.selection.slide.clone();
        let before_count = h
            .editor
            .session
            .course
            .slide(&slide_id)
            .expect("slide")
            .objects
            .len();

        h.editor.ui.ai_panel.running = true;
        h.editor.set_ai_result(
            AiPurpose::AiPanel,
            Ok(ChatReply {
                text: "Key safety takeaway for learners.".to_owned(),
                truncated: false,
            }),
        );
        assert!(!h.editor.ui.ai_panel.running);
        assert_eq!(h.editor.ui.ai_panel.history.len(), 1);

        let reply_text = h.editor.ui.ai_panel.history[0].text.clone();
        assert!(insert_reply_as_text_box(&mut h.editor, &reply_text));

        let after_insert = h
            .editor
            .session
            .course
            .slide(&slide_id)
            .expect("slide")
            .objects
            .len();
        assert_eq!(after_insert, before_count + 1);
        assert!(h.editor.selection.object.is_some());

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
    fn m43_s10_ai_panel_opens_from_ribbon_and_view_panels_and_closes() {
        let ai_tab = spec::tab("ai").expect("ai tab");
        let agents_group = ai_tab
            .groups
            .iter()
            .find(|g| g.id == "ai.agents")
            .expect("ai.agents group");
        let ai_panel_item = agents_group
            .items
            .iter()
            .find(|item| item.id == "ai.panel")
            .expect("ai.panel ribbon item");
        assert_eq!(
            ai_panel_item.action,
            Action::Ui(UiAction::PanelAt(Panel::Ai, Some(panels::Section::AiChat)))
        );

        let mut h = harness(true);
        assert!(!panels::is_shown(&h.editor, Panel::Ai));

        panels::open_at(&mut h.editor, Panel::Ai, Some(panels::Section::AiChat));
        for _ in 0..3 {
            h.idle_frame();
        }
        assert!(panels::is_shown(&h.editor, Panel::Ai));
        assert!(h.editor.ui.dock.rect(Panel::Ai).is_some());

        panels::close(&mut h.editor, Panel::Ai);
        for _ in 0..3 {
            h.idle_frame();
        }
        assert!(!panels::is_shown(&h.editor, Panel::Ai));
    }

    #[test]
    fn m43_s10_media_generation_controls_stay_disabled_with_reason() {
        let ai_tab = spec::tab("ai").expect("ai tab");
        let media_group = ai_tab
            .groups
            .iter()
            .find(|g| g.id == "ai.media")
            .expect("ai.media group");

        let mut found = Vec::new();
        fn collect(items: &[Item], out: &mut Vec<(&'static str, Action)>) {
            for item in items {
                out.push((item.id, item.action));
                if let Menu::Items(sub) = item.menu {
                    collect(sub, out);
                }
            }
        }
        collect(media_group.items, &mut found);

        for id in ["ai.insert_image", "ai.audio.effect", "ai.audio.music"] {
            let action = found
                .iter()
                .find(|(item_id, _)| *item_id == id)
                .map(|(_, action)| *action)
                .expect("media generation item exists");
            assert_eq!(
                action,
                Action::NotYet("AI media generation"),
                "{id} must stay NotYet(\"AI media generation\")"
            );
        }
    }

    #[test]
    fn m43_s10_cli_agents_drawn_disabled_when_automation_unavailable() {
        let mut h = harness(true);
        h.editor.set_automation_available(false);
        h.editor.open_ai_settings();
        h.editor.ui.ai.tab = crate::ai_settings::AiSettingsTab::Features;
        for _ in 0..3 {
            h.idle_frame();
        }

        let claude_pos = h
            .find_text("Claude Code (your Claude plan)")
            .expect("Claude Code option is rendered");
        let codex_pos = h
            .find_text("Codex (your ChatGPT plan)")
            .expect("Codex option is rendered");
        let endpoint_pos = h
            .find_text("An API endpoint")
            .expect("Endpoint option is rendered");

        // Clicking disabled CLI agent options must not switch away from Endpoint.
        h.click_at(claude_pos);
        h.idle_frame();
        assert_eq!(h.editor.ui.ai.source, AiSource::Endpoint);

        h.click_at(codex_pos);
        h.idle_frame();
        assert_eq!(h.editor.ui.ai.source, AiSource::Endpoint);

        // Endpoint remains selectable.
        h.click_at(endpoint_pos);
        h.idle_frame();
        assert_eq!(h.editor.ui.ai.source, AiSource::Endpoint);
    }
}
