//! Feedback Layouts view: edits the course-wide designs new Correct, Incorrect and Try again
//! layers start from. It is Master View with a different left panel and ribbon tab: the hidden
//! layouts slide is the selected slide and the chosen layout is its selected layer, so the
//! normal Insert and Home tools, the canvas and the Triggers panel all work on it.

use coursecraft_course::{FEEDBACK_LAYOUTS_ID, FeedbackKind};
use egui::{Align2, FontId, Sense, Ui};
use serde_json::json;

use crate::{Editor, tl};

/// The name shown for a layout.
#[must_use]
pub fn kind_label(kind: FeedbackKind) -> String {
    match kind {
        FeedbackKind::Correct => tl!("Correct").to_owned(),
        FeedbackKind::Incorrect => tl!("Incorrect").to_owned(),
        FeedbackKind::TryAgain => tl!("Try again").to_owned(),
    }
}

impl Editor {
    /// True while the Feedback Layouts view is open.
    #[must_use]
    pub fn is_feedback_layouts_view(&self) -> bool {
        self.ui.feedback_layouts_view
    }

    /// The layout being edited, when the view is open. A selected existing
    /// layout layer wins; otherwise (a deleted layout is selected) the
    /// chosen kind is remembered, so Reset can still restore it.
    #[must_use]
    pub fn current_feedback_kind(&self) -> Option<FeedbackKind> {
        if !self.ui.feedback_layouts_view {
            return None;
        }
        if let Some(kind) = self
            .selection
            .layer
            .as_deref()
            .and_then(FeedbackKind::from_layer_id)
            .filter(|kind| self.session.course.feedback_layout(*kind).is_some())
        {
            return Some(kind);
        }
        Some(self.ui.feedback_layout_kind)
    }

    /// Drop transient canvas/tool state that belongs to the slide and layer
    /// being left, when switching between Master View and Feedback Layouts.
    pub(crate) fn clear_mode_transients(&mut self) {
        self.exit_edit_state();
        self.ui.placement_tool = None;
        self.ui.placement_drag = None;
        self.ui.canvas_drag = None;
        self.ui.inline_edit = None;
        self.ui.crop_edit = None;
        self.ui.crop_drag = None;
        self.ui.group_focus = None;
        self.ui.master_rename = None;
    }

    /// Open the Feedback Layouts view. A course without layouts gets them made from the
    /// built-in defaults first (one undo step).
    pub fn enter_feedback_layouts_view(&mut self) {
        if self.ui.feedback_layouts_view {
            return;
        }
        self.flush_pending_edits();
        if self.session.course.feedback_layouts.is_none()
            && self.run("feedback_layouts.init", json!({})).is_none()
        {
            return;
        }
        if !self.ui.master_view {
            self.enter_master_view();
        } else {
            // Switching modes inside Master View: the transients belong to
            // the slide being left.
            self.clear_mode_transients();
        }
        self.ui.feedback_layouts_view = true;
        self.ui.pending_apply_feedback = None;
        self.select_feedback_layout(FeedbackKind::Correct);
    }

    /// Close the Feedback Layouts view and go back to the slide that was open.
    pub fn leave_feedback_layouts_view(&mut self) {
        if self.ui.feedback_layouts_view {
            self.leave_master_view();
        }
    }

    /// Edit another layout. A kind the layouts no longer hold leaves nothing
    /// selected, but stays the chosen kind so Reset can restore it.
    pub fn select_feedback_layout(&mut self, kind: FeedbackKind) {
        self.flush_pending_edits();
        self.ui.feedback_layout_kind = kind;
        self.selection.slide = FEEDBACK_LAYOUTS_ID.to_owned();
        self.selection.layer = self
            .session
            .course
            .feedback_layout(kind)
            .map(|layer| layer.id.clone());
        self.selection.clear_objects();
    }

    /// Keep the selection inside the layouts after any course change (undo included).
    pub(crate) fn repair_feedback_layouts_selection(&mut self) {
        if self.session.course.feedback_layouts.is_none() {
            // The layouts are gone (their creation was undone): nothing left to edit.
            self.leave_feedback_layouts_view();
            return;
        }
        self.selection.slide = FEEDBACK_LAYOUTS_ID.to_owned();
        // A layout layer picked outside the panel (the Layers panel, say)
        // becomes the chosen kind.
        if let Some(kind) = self
            .selection
            .layer
            .as_deref()
            .and_then(FeedbackKind::from_layer_id)
            .filter(|kind| self.session.course.feedback_layout(*kind).is_some())
        {
            self.ui.feedback_layout_kind = kind;
            return;
        }
        // Otherwise follow the chosen kind: its layer when it exists, and
        // nothing selected when it was deleted (Reset brings it back).
        match self
            .session
            .course
            .feedback_layout(self.ui.feedback_layout_kind)
        {
            Some(layout) => {
                let id = layout.id.clone();
                if self.selection.layer.as_deref() != Some(id.as_str()) {
                    self.selection.layer = Some(id);
                    self.selection.clear_objects();
                }
            }
            None => {
                self.selection.layer = None;
                self.selection.clear_objects();
            }
        }
    }

    /// Put the selected layout back to the built-in default.
    pub fn reset_feedback_layout(&mut self) {
        if let Some(kind) = self.current_feedback_kind() {
            self.flush_pending_edits();
            self.run("feedback_layouts.reset", json!({ "kind": kind }));
            self.select_feedback_layout(kind);
        }
    }

    /// Ask before applying the selected layout to the existing questions.
    pub fn ask_apply_feedback_layout(&mut self) {
        if let Some(kind) = self.current_feedback_kind() {
            self.flush_pending_edits();
            self.ui.pending_apply_feedback = Some(kind);
        }
    }

    /// How many existing question layers applying `kind` would change.
    #[must_use]
    pub fn feedback_apply_count(&self, kind: FeedbackKind) -> usize {
        coursecraft_engine::feedback_apply_count(&self.session.course, kind)
    }
}

/// The left panel of the Feedback Layouts view.
pub fn show_panel(editor: &mut Editor, ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    ui.add_space(coursecraft_render::PANEL_MARGIN);
    let close = ui.add_sized(
        [
            (ui.available_width() - coursecraft_render::PANEL_MARGIN * 2.0).max(1.0),
            30.0,
        ],
        egui::Button::new(
            egui::RichText::new(tl!("Close feedback layouts"))
                .color(p.accent_text)
                .size(coursecraft_render::SIZE_BODY),
        ),
    );
    if close.clicked() {
        editor.leave_feedback_layouts_view();
        return;
    }
    ui.add_space(8.0);
    ui.label(
        egui::RichText::new(tl!("Feedback layouts"))
            .color(p.text_secondary)
            .size(coursecraft_render::SIZE_CAPTION)
            .strong(),
    );
    ui.add_space(4.0);
    let current = editor.current_feedback_kind();
    let mut pick = None;
    for kind in FeedbackKind::ALL {
        let present = editor.session.course.feedback_layout(kind).is_some();
        let label = if present {
            kind_label(kind)
        } else {
            crate::i18n::translate_with("{kind} (reset to restore)", &[("kind", &kind_label(kind))])
        };
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), Sense::click());
        let selected = current == Some(kind);
        let fill = if selected {
            p.accent_subtle
        } else if resp.hovered() {
            p.hover
        } else {
            p.input
        };
        ui.painter().rect_filled(rect, 4.0, fill);
        ui.painter().text(
            rect.left_center() + egui::vec2(10.0, 0.0),
            Align2::LEFT_CENTER,
            label.as_str(),
            FontId::proportional(coursecraft_render::SIZE_BODY),
            p.text,
        );
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
        if resp.clicked() {
            pick = Some(kind);
        }
        ui.add_space(2.0);
    }
    if let Some(kind) = pick {
        editor.select_feedback_layout(kind);
    }
    ui.add_space(8.0);
    ui.label(
        egui::RichText::new(tl!(
            "New feedback layers start from these. Existing questions change only when you apply a layout."
        ))
        .color(p.text_secondary)
        .size(coursecraft_render::SIZE_CAPTION),
    );
}

/// Asks before replacing the layers of every existing question with the layout.
pub fn show_apply_dialog(editor: &mut Editor, ctx: &egui::Context) {
    let Some(kind) = editor.ui.pending_apply_feedback else {
        return;
    };
    let count = editor.feedback_apply_count(kind);
    let mut close = false;
    let mut apply = false;
    let mut open = true;
    crate::dialog::Dialog::new(tl!("Apply to existing questions"), egui::Id::unique(("coursecraft_dialog", "Apply to existing questions")))
        .open(&mut open)
        .show(ctx, |ui| {
            let layers = crate::i18n::trn_count(
                count,
                "{n} existing {kind} layer",
                "{n} existing {kind} layers",
            );
            let layers = craft_i18n::fmt(&layers, &[("kind", &kind_label(kind))]);
            ui.label(crate::i18n::translate_with(
                "Replace {layers} with this layout? Their current content is replaced. You can undo this.",
                &[("layers", &layers)],
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if count > 0 && crate::destructive_action_button(ui, tl!("Apply to existing questions")).clicked() {
                    apply = true;
                }
                if ui.button(tl!("Cancel")).clicked() {
                    close = true;
                }
            });
        });
    if !open {
        close = true;
    }
    if apply {
        editor.run("feedback_layouts.apply", json!({ "kind": kind }));
        editor.ui.pending_apply_feedback = None;
    } else if close {
        editor.ui.pending_apply_feedback = None;
    }
}
