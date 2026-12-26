//! Insert › Slide › Convert to Custom Question (M41 task 10).
//!
//! A dialog that turns an ordinary slide's own objects into a graded question without
//! moving or restyling anything. The dialog only collects the mapping; the work is the
//! `question.convert_slide` command, one undo step.

use std::collections::{BTreeMap, BTreeSet};

use coursecraft_course::{Event, Object, ObjectKind, Slide};
use serde_json::{Value as Json, json};

use crate::dialog::Dialog;
use crate::{Editor, tl};

/// What the slide becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConvertKind {
    PickOne,
    PickMany,
    DragDrop,
    Hotspot,
    TextEntry,
    Custom,
}

impl ConvertKind {
    /// The kinds in the order the dialog lists them.
    pub const ALL: [Self; 6] = [
        Self::PickOne,
        Self::PickMany,
        Self::DragDrop,
        Self::Hotspot,
        Self::TextEntry,
        Self::Custom,
    ];

    /// The `type` the command takes.
    #[must_use]
    pub fn command_name(self) -> &'static str {
        match self {
            Self::PickOne => "pick_one",
            Self::PickMany => "pick_many",
            Self::DragDrop => "drag_drop",
            Self::Hotspot => "hotspot",
            Self::TextEntry => "text_entry",
            Self::Custom => "custom",
        }
    }

    /// The localized name.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::PickOne => tl!("Pick one").to_owned(),
            Self::PickMany => tl!("Pick many").to_owned(),
            Self::DragDrop => tl!("Drag and drop").to_owned(),
            Self::Hotspot => tl!("Hotspot").to_owned(),
            Self::TextEntry => tl!("Text entry").to_owned(),
            Self::Custom => tl!("Custom").to_owned(),
        }
    }
}

/// What the author has picked so far.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvertDialogState {
    pub slide_id: String,
    pub kind: ConvertKind,
    /// The text object that already asks the question.
    pub prompt_object: Option<String>,
    /// Pick one / pick many: the answer objects, in slide order.
    pub answers: BTreeSet<String>,
    /// The answers that are correct.
    pub correct: BTreeSet<String>,
    /// Drag and drop: each drag item and the target it belongs on.
    pub drag: BTreeMap<String, Option<String>>,
    /// Drag and drop: targets no item belongs on.
    pub extra_targets: BTreeSet<String>,
    pub picture: Option<String>,
    pub input: Option<String>,
    /// Text entry: accepted answers, one per line.
    pub accepted: String,
    pub case_sensitive: bool,
    /// Add the Correct and Incorrect feedback layers.
    pub feedback: bool,
}

/// Objects a converted question may use at all: on the base layer and drawn to learners.
#[must_use]
pub fn base_objects(slide: &Slide) -> Vec<&Object> {
    slide
        .objects
        .iter()
        .filter(|o| !o.is_placeholder())
        .collect()
}

fn clicked(slide: &Slide, id: &str) -> bool {
    slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        .any(|t| matches!(&t.when, Event::Click { object } if object == id))
}

fn is_answer(slide: &Slide, o: &Object) -> bool {
    matches!(o.kind, ObjectKind::Text { .. } | ObjectKind::Button { .. })
        && o.drag.is_none()
        && !clicked(slide, &o.id)
        && slide.interactive_group_of_object(&o.id).is_none()
}

fn is_drag_item(slide: &Slide, o: &Object) -> bool {
    o.drag.is_none() && !clicked(slide, &o.id) && slide.interactive_group_of_object(&o.id).is_none()
}

/// A drop target the engine accepts: not draggable and not in an interactive
/// group (a drop on a group member never reaches the target).
fn is_drop_target(slide: &Slide, o: &Object) -> bool {
    o.drag.is_none() && slide.interactive_group_of_object(&o.id).is_none()
}

/// A picture a hotspot question can use.
fn is_hotspot_picture(slide: &Slide, o: &Object) -> bool {
    matches!(o.kind, ObjectKind::Image { .. })
        && o.drag.is_none()
        && slide.interactive_group_of_object(&o.id).is_none()
}

/// The name an object goes by in the dialog.
fn name_of(slide: &Slide, o: &Object) -> String {
    crate::triggers::object_name(slide, &o.id)
}

impl ConvertDialogState {
    /// A fresh dialog for `slide`: the first text object asks the question, the first
    /// picture and text entry are preselected for the kinds that need them.
    #[must_use]
    pub fn new(slide: &Slide) -> Self {
        let objects = base_objects(slide);
        Self {
            slide_id: slide.id.clone(),
            kind: ConvertKind::PickOne,
            prompt_object: objects
                .iter()
                .find(|o| matches!(o.kind, ObjectKind::Text { .. }))
                .map(|o| o.id.clone()),
            answers: BTreeSet::new(),
            correct: BTreeSet::new(),
            drag: BTreeMap::new(),
            extra_targets: BTreeSet::new(),
            picture: objects
                .iter()
                .find(|o| is_hotspot_picture(slide, o))
                .map(|o| o.id.clone()),
            input: objects
                .iter()
                .find(|o| matches!(o.kind, ObjectKind::TextEntry { .. }))
                .map(|o| o.id.clone()),
            accepted: String::new(),
            case_sensitive: false,
            feedback: true,
        }
    }

    /// The command's parameters for what is picked, or why Convert is not ready yet.
    ///
    /// # Errors
    /// The reason, in the interface language, the picks cannot be converted yet.
    pub fn request(&self, slide: &Slide) -> Result<Json, String> {
        let ordered = |set: &BTreeSet<String>| -> Vec<String> {
            slide
                .objects
                .iter()
                .filter(|o| set.contains(&o.id))
                .map(|o| o.id.clone())
                .collect()
        };
        let mut p = json!({
            "slide": self.slide_id,
            "type": self.kind.command_name(),
            "feedback": self.feedback,
        });
        // One object, one job: the prompt object cannot also be an answer,
        // a drag item or target, the picture or the text entry.
        if let Some(prompt) = &self.prompt_object {
            let reused = self.answers.contains(prompt)
                || self.correct.contains(prompt)
                || self.drag.contains_key(prompt)
                || self
                    .drag
                    .values()
                    .any(|target| target.as_deref() == Some(prompt.as_str()))
                || self.extra_targets.contains(prompt)
                || self.picture.as_deref() == Some(prompt.as_str())
                || self.input.as_deref() == Some(prompt.as_str());
            if reused {
                return Err(tl!(
                    "The object that asks the question cannot also be used as an answer."
                )
                .to_owned());
            }
            p["prompt_object"] = json!(prompt);
        }
        match self.kind {
            ConvertKind::PickOne | ConvertKind::PickMany => {
                let answers = ordered(&self.answers);
                if answers.len() > 20 {
                    return Err(tl!("Tick at most 20 objects as answers.").to_owned());
                }
                if answers
                    .iter()
                    .any(|id| !slide.object(id).is_some_and(|(o, _)| is_answer(slide, o)))
                {
                    return Err(tl!("Tick objects that can be answers.").to_owned());
                }
                if answers.len() < 2 {
                    return Err(tl!("Tick at least two objects as answers.").to_owned());
                }
                let correct: Vec<String> = answers
                    .iter()
                    .filter(|id| self.correct.contains(*id))
                    .cloned()
                    .collect();
                if correct.is_empty() {
                    return Err(tl!("Mark which answer is correct.").to_owned());
                }
                if self.kind == ConvertKind::PickOne && correct.len() != 1 {
                    return Err(tl!("Pick one needs exactly one correct answer.").to_owned());
                }
                p["answers"] = json!(answers);
                p["correct"] = json!(correct);
            }
            ConvertKind::DragDrop => {
                let mut items = Vec::new();
                let mut targets: BTreeSet<&str> = BTreeSet::new();
                for object in &slide.objects {
                    if let Some(target) = self.drag.get(&object.id) {
                        if !is_drag_item(slide, object) {
                            return Err(tl!("Tick objects that can be drag items.").to_owned());
                        }
                        let Some(target) = target else {
                            return Err(tl!("Choose where each drag item belongs.").to_owned());
                        };
                        if self.drag.contains_key(target)
                            || !slide
                                .object(target)
                                .is_some_and(|(o, _)| is_drop_target(slide, o))
                        {
                            return Err(tl!("A drag item cannot also be a drop target.").to_owned());
                        }
                        targets.insert(target.as_str());
                        items.push(json!({ "item": object.id, "target": target }));
                    }
                }
                if items.len() > 20 {
                    return Err(tl!("Tick at most 20 drag items.").to_owned());
                }
                if items.is_empty() {
                    return Err(tl!("Tick at least one drag item.").to_owned());
                }
                let extra = ordered(&self.extra_targets);
                if extra.iter().any(|id| {
                    !slide
                        .object(id)
                        .is_some_and(|(o, _)| is_drop_target(slide, o))
                }) {
                    return Err(tl!("A drag item cannot also be a drop target.").to_owned());
                }
                if targets.len().saturating_add(extra.len()) > 20 {
                    return Err(tl!("Choose at most 20 drop targets.").to_owned());
                }
                p["items"] = json!(items);
                p["targets"] = json!(extra);
            }
            ConvertKind::Hotspot => {
                let Some(picture) = &self.picture else {
                    return Err(tl!("Pick a picture on the slide.").to_owned());
                };
                if !slide
                    .object(picture)
                    .is_some_and(|(o, _)| is_hotspot_picture(slide, o))
                {
                    return Err(tl!("Pick a picture on the slide.").to_owned());
                }
                p["picture"] = json!(picture);
            }
            ConvertKind::TextEntry => {
                let Some(input) = &self.input else {
                    return Err(tl!("Pick a text entry on the slide.").to_owned());
                };
                if !slide.object(input).is_some_and(|(o, layer)| {
                    layer.is_none()
                        && matches!(o.kind, ObjectKind::TextEntry { .. })
                        && !o.is_placeholder()
                }) {
                    return Err(tl!("Pick a text entry on the slide.").to_owned());
                }
                let accepted: Vec<&str> = self
                    .accepted
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .collect();
                if accepted.is_empty() {
                    return Err(tl!("Type at least one accepted answer.").to_owned());
                }
                if accepted.len() > 50 {
                    return Err(tl!("Type at most 50 accepted answers.").to_owned());
                }
                if accepted.iter().any(|answer| answer.chars().count() > 500) {
                    return Err(
                        tl!("Each accepted answer can be at most 500 characters.").to_owned()
                    );
                }
                p["input"] = json!(input);
                p["accepted"] = json!(accepted);
                p["case_sensitive"] = json!(self.case_sensitive);
            }
            ConvertKind::Custom => {}
        }
        Ok(p)
    }

    /// One line per fact the question will be graded on.
    #[must_use]
    pub fn preview(&self, slide: &Slide) -> Vec<String> {
        let name = |id: &str| {
            slide
                .object(id)
                .map_or_else(|| id.to_owned(), |(o, _)| name_of(slide, o))
        };
        let mut lines = vec![craft_i18n::fmt(
            tl!("Becomes a {kind} question."),
            &[("kind", &self.kind.label())],
        )];
        match self.kind {
            ConvertKind::PickOne | ConvertKind::PickMany => {
                for o in &slide.objects {
                    if self.answers.contains(&o.id) {
                        let line = if self.correct.contains(&o.id) {
                            craft_i18n::fmt(tl!("{name}: correct"), &[("name", &name_of(slide, o))])
                        } else {
                            craft_i18n::fmt(tl!("{name}: wrong"), &[("name", &name_of(slide, o))])
                        };
                        lines.push(line);
                    }
                }
            }
            ConvertKind::DragDrop => {
                for o in &slide.objects {
                    if let Some(Some(target)) = self.drag.get(&o.id) {
                        lines.push(craft_i18n::fmt(
                            tl!("{item} belongs on {target}"),
                            &[("item", &name_of(slide, o)), ("target", &name(target))],
                        ));
                    }
                }
            }
            ConvertKind::Hotspot => {
                if let Some(picture) = &self.picture {
                    lines.push(craft_i18n::fmt(
                        tl!("Learners click {picture}; edit the regions in the Question panel."),
                        &[("picture", &name(picture))],
                    ));
                }
            }
            ConvertKind::TextEntry => {
                if let Some(input) = &self.input {
                    lines.push(craft_i18n::fmt(
                        tl!("Correct when {input} holds one of the accepted answers."),
                        &[("input", &name(input))],
                    ));
                }
            }
            ConvertKind::Custom => {
                lines.push(
                    tl!("Starts with a condition you edit in the Question panel.").to_owned(),
                );
            }
        }
        lines
    }
}

/// Open the dialog for the selected slide.
pub fn open_dialog(editor: &mut Editor) {
    let Some(slide) = editor
        .session
        .course
        .slides()
        .find(|s| s.id == editor.selection.slide)
    else {
        return;
    };
    editor.ui.convert_dialog = Some(ConvertDialogState::new(slide));
}

/// Why the selected slide cannot be converted, when it cannot.
pub fn available(editor: &Editor) -> Result<(), &'static str> {
    match editor
        .session
        .course
        .slides()
        .find(|s| s.id == editor.selection.slide)
    {
        None => Err("Select a normal slide first"),
        Some(slide) if slide.question.is_some() => Err("This slide already has a question"),
        Some(slide) if slide.draw.is_some() => Err("A draw slide has no question of its own"),
        Some(_) => Ok(()),
    }
}

/// Pick one object from `options` in a combo; `None` clears it.
fn object_combo(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    current: &mut Option<String>,
    options: &[(&str, String)],
    none: Option<&str>,
) {
    let shown = current
        .as_deref()
        .and_then(|c| options.iter().find(|(id, _)| *id == c))
        .map_or_else(|| none.unwrap_or("").to_owned(), |(_, n)| n.clone());
    egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            if let Some(none) = none
                && ui.selectable_label(current.is_none(), none).clicked()
            {
                *current = None;
            }
            for (id, name) in options {
                if ui
                    .selectable_label(current.as_deref() == Some(*id), name)
                    .clicked()
                {
                    *current = Some((*id).to_owned());
                }
            }
        });
}

fn body(ui: &mut egui::Ui, state: &mut ConvertDialogState, slide: &Slide) {
    ui.label(tl!(
        "Turn this slide into a graded question. Your objects stay where they are."
    ));
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        for kind in ConvertKind::ALL {
            if ui
                .selectable_label(state.kind == kind, kind.label())
                .clicked()
            {
                state.kind = kind;
            }
        }
    });
    ui.separator();
    let objects = base_objects(slide);
    let texts: Vec<(&str, String)> = objects
        .iter()
        .filter(|o| matches!(o.kind, ObjectKind::Text { .. }))
        .map(|o| (o.id.as_str(), name_of(slide, o)))
        .collect();
    if !texts.is_empty() {
        let previous_prompt = state.prompt_object.clone();
        ui.horizontal(|ui| {
            ui.label(tl!("Object that asks the question:"));
            object_combo(
                ui,
                "convert_prompt",
                &mut state.prompt_object,
                &texts,
                Some(tl!("None")),
            );
        });
        // The new prompt object leaves every other role it held.
        if state.prompt_object != previous_prompt
            && let Some(prompt) = &state.prompt_object
        {
            state.answers.remove(prompt);
            state.correct.remove(prompt);
            state.drag.remove(prompt);
            for target in state.drag.values_mut() {
                if target.as_deref() == Some(prompt.as_str()) {
                    *target = None;
                }
            }
            state.extra_targets.remove(prompt);
        }
        ui.add_space(4.0);
    }
    match state.kind {
        ConvertKind::PickOne | ConvertKind::PickMany => {
            ui.label(tl!(
                "Tick the objects that are answers, then mark the correct one."
            ));
            let mut clear_others = None;
            for o in objects.iter().filter(|o| {
                is_answer(slide, o) && state.prompt_object.as_deref() != Some(o.id.as_str())
            }) {
                ui.horizontal(|ui| {
                    let mut on = state.answers.contains(&o.id);
                    if crate::widgets::checkbox(ui, &mut on, name_of(slide, o)).changed() {
                        if on {
                            state.answers.insert(o.id.clone());
                        } else {
                            state.answers.remove(&o.id);
                            state.correct.remove(&o.id);
                        }
                    }
                    if on {
                        let mut right = state.correct.contains(&o.id);
                        if crate::widgets::checkbox(ui, &mut right, tl!("Correct")).changed() {
                            if right {
                                state.correct.insert(o.id.clone());
                                if state.kind == ConvertKind::PickOne {
                                    clear_others = Some(o.id.clone());
                                }
                            } else {
                                state.correct.remove(&o.id);
                            }
                        }
                    }
                });
            }
            if let Some(keep) = clear_others {
                state.correct.retain(|id| *id == keep);
            }
            ui.label(tl!(
                "Only text and button objects without their own click trigger can be answers."
            ));
        }
        ConvertKind::DragDrop => {
            ui.label(tl!(
                "Tick the drag items and choose the target each belongs on."
            ));
            let targets: Vec<(&str, String)> = objects
                .iter()
                .filter(|o| {
                    is_drop_target(slide, o)
                        && state.prompt_object.as_deref() != Some(o.id.as_str())
                })
                .map(|o| (o.id.as_str(), name_of(slide, o)))
                .collect();
            for o in objects.iter().filter(|o| {
                is_drag_item(slide, o) && state.prompt_object.as_deref() != Some(o.id.as_str())
            }) {
                ui.horizontal(|ui| {
                    let mut on = state.drag.contains_key(&o.id);
                    if crate::widgets::checkbox(ui, &mut on, name_of(slide, o)).changed() {
                        if on {
                            state.drag.insert(o.id.clone(), None);
                            state.extra_targets.remove(&o.id);
                            // It stops being a target anything belongs on.
                            for target in state.drag.values_mut() {
                                if target.as_deref() == Some(o.id.as_str()) {
                                    *target = None;
                                }
                            }
                        } else {
                            state.drag.remove(&o.id);
                        }
                    }
                    if on {
                        ui.label(tl!("belongs on"));
                        let others: Vec<(&str, String)> = targets
                            .iter()
                            .filter(|(id, _)| *id != o.id && !state.drag.contains_key(*id))
                            .cloned()
                            .collect();
                        let mut target = state.drag.get(&o.id).cloned().flatten();
                        object_combo(
                            ui,
                            ("convert_target", &o.id),
                            &mut target,
                            &others,
                            Some(tl!("Choose…")),
                        );
                        state.drag.insert(o.id.clone(), target);
                    }
                });
            }
            ui.add_space(4.0);
            ui.label(tl!("Extra targets that no item belongs on (optional):"));
            let chosen_targets: BTreeSet<&str> = state
                .drag
                .values()
                .filter_map(|target| target.as_deref())
                .collect();
            for o in &objects {
                if state.drag.contains_key(&o.id)
                    || !is_drop_target(slide, o)
                    || state.prompt_object.as_deref() == Some(o.id.as_str())
                    || chosen_targets.contains(o.id.as_str())
                {
                    continue;
                }
                let mut on = state.extra_targets.contains(&o.id);
                if crate::widgets::checkbox(ui, &mut on, name_of(slide, o)).changed() {
                    if on {
                        state.extra_targets.insert(o.id.clone());
                    } else {
                        state.extra_targets.remove(&o.id);
                    }
                }
            }
        }
        ConvertKind::Hotspot => {
            let pictures: Vec<(&str, String)> = objects
                .iter()
                .filter(|o| is_hotspot_picture(slide, o))
                .map(|o| (o.id.as_str(), name_of(slide, o)))
                .collect();
            if pictures.is_empty() {
                ui.label(tl!("This slide has no picture to use."));
            } else {
                ui.horizontal(|ui| {
                    ui.label(tl!("Picture:"));
                    object_combo(ui, "convert_picture", &mut state.picture, &pictures, None);
                });
            }
        }
        ConvertKind::TextEntry => {
            let inputs: Vec<(&str, String)> = objects
                .iter()
                .filter(|o| matches!(o.kind, ObjectKind::TextEntry { .. }))
                .map(|o| (o.id.as_str(), name_of(slide, o)))
                .collect();
            if inputs.is_empty() {
                ui.label(tl!("This slide has no text entry to use."));
            } else {
                ui.horizontal(|ui| {
                    ui.label(tl!("Text entry:"));
                    object_combo(ui, "convert_input", &mut state.input, &inputs, None);
                });
                ui.label(tl!("Accepted answers, one per line:"));
                crate::widgets::text_field(
                    ui,
                    egui::TextEdit::multiline(&mut state.accepted)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                crate::widgets::checkbox(
                    ui,
                    &mut state.case_sensitive,
                    tl!("Match upper and lower case"),
                );
            }
        }
        ConvertKind::Custom => {
            ui.label(tl!(
                "The question is graded by a condition. Edit it in the Question panel after converting."
            ));
        }
    }
    ui.separator();
    crate::widgets::checkbox(
        ui,
        &mut state.feedback,
        tl!("Add Correct and Incorrect feedback layers"),
    );
    ui.add_space(4.0);
    ui.label(egui::RichText::new(tl!("What will be graded")).strong());
    for line in state.preview(slide) {
        ui.label(line);
    }
}

/// Draw the dialog while it is open.
pub fn show_dialog(editor: &mut Editor, ctx: &egui::Context) {
    let Some(mut state) = editor.ui.convert_dialog.take() else {
        return;
    };
    let slide = editor
        .session
        .course
        .slides()
        .find(|s| s.id == state.slide_id)
        .cloned();
    let Some(slide) = slide else {
        return;
    };
    let mut open = true;
    let mut convert = false;
    let mut cancel = false;
    let ready = state.request(&slide);
    Dialog::new(
        tl!("Convert to custom question"),
        egui::Id::unique(("coursecraft_dialog", "convert_question")),
    )
    .width(crate::dialog::DIALOG_MEDIUM)
    .open(&mut open)
    .show_with_footer(ctx, |dialog| {
        let why = ready.as_ref().err().map_or("", |why| why.as_str());
        dialog.body(|ui| {
            body(ui, &mut state, &slide);
            if !why.is_empty() {
                let color = coursecraft_render::palette(ui.ctx()).text_secondary;
                ui.add(egui::Label::new(egui::RichText::new(why).color(color)).wrap());
            }
        });
        match dialog.actions(
            crate::dialog::Actions::new()
                .cancel(tl!("Cancel"))
                .primary_enabled(tl!("Convert"), why.is_empty(), why),
        ) {
            Some(crate::dialog::Action::Primary) => convert = true,
            Some(_) => cancel = true,
            None => {}
        }
    });
    if convert && let Ok(params) = state.request(&slide) {
        // A failed conversion keeps the dialog and its picks, so the author
        // can fix them instead of starting over.
        if editor.run("question.convert_slide", params).is_some() {
            editor.selection.clear_objects();
            crate::dock::request_bottom_tab(editor, crate::BottomTab::Question);
            return;
        }
    }
    if open && !cancel {
        editor.ui.convert_dialog = Some(state);
    }
}
