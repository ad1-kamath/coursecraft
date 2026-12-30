//! Components: the window that saves, places and manages them, the view that edits an
//! original, and the Component section of Properties (docs/ui/ribbon.md › Insert).
//!
//! A component is a slide the course never plays, so editing its original is Master View with
//! another left panel, as the Feedback Layouts view is: the canvas, Home, Insert and Triggers
//! work on it as they are.

use coursecraft_course::ComponentAspect;
use egui::{Align2, FontId, RichText, Sense, TextEdit, Ui};
use serde_json::{Value as Json, json};

use crate::dialog::{Action, Actions, Dialog, help, section};
use crate::{Editor, tl};

/// Longest component name the field takes, in characters.
const MAX_NAME_CHARS: usize = 120;

/// What a selection has of its own: per aspect, the objects that differ.
type Differences = Vec<(ComponentAspect, Vec<String>)>;

/// The Components window and the questions it asks.
#[derive(Debug, Clone, Default)]
pub struct ComponentsUi {
    /// The Components window.
    pub open: bool,
    /// The name typed for a new component.
    pub name: String,
    /// The component being renamed, and the name typed so far.
    pub rename: Option<(String, String)>,
    /// The component waiting for a delete confirmation.
    pub delete: Option<String>,
    /// The component whose original the canvas edits (only with `master_view`).
    pub editing: Option<String>,
    /// The Component section's last comparison: the revision, slide and objects it is of.
    differences: Option<(u64, String, Vec<String>, Differences)>,
    /// Whether the triggers of a copy differ, for the revision, slide and group it is of.
    own_triggers: Option<(u64, String, String, bool)>,
}

impl ComponentsUi {
    /// True when the Components window holds an unsaved new name or inline rename draft.
    #[must_use]
    pub(crate) fn has_unsaved_draft(&self, course: &coursecraft_course::Course) -> bool {
        if !self.open {
            return false;
        }
        if !self.name.trim().is_empty() {
            return true;
        }
        if let Some((id, draft)) = &self.rename {
            let current = course.component(id).map_or("", |comp| comp.title.as_str());
            if draft.trim() != current {
                return true;
            }
        }
        false
    }
}

/// What a click in the window or the Properties section asks for.
enum Request {
    Create,
    Insert(String),
    Edit(String),
    StartRename(String, String),
    Rename(String, String),
    Delete(String),
}

/// The name shown for an aspect that differs.
fn aspect_label(aspect: ComponentAspect) -> &'static str {
    match aspect {
        ComponentAspect::Text => tl!("Own text"),
        ComponentAspect::Picture => tl!("Own picture"),
        ComponentAspect::Fill => tl!("Own fill"),
        ComponentAspect::Visibility => tl!("Own visibility"),
        ComponentAspect::Other => tl!("Own look or place"),
    }
}

/// The copy the whole selection belongs to: its group and its component's id.
fn selected_copy(editor: &Editor) -> Option<(String, String)> {
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let copy = slide.component_copy_of(editor.selection.object.as_deref()?)?;
    editor
        .selection
        .ids()
        .iter()
        .all(|id| copy.source_of(id).is_some())
        .then(|| (copy.group.clone(), copy.component.clone()))
}

/// Whether Properties shows the Component section.
pub(crate) fn section_applies(editor: &Editor) -> bool {
    !editor.is_editing_custom_state() && selected_copy(editor).is_some()
}

/// Whether the Components window can be used on the slide that is open.
pub(crate) fn available(editor: &Editor) -> Result<(), &'static str> {
    if editor.is_editing_custom_state() {
        Err(crate::ribbon::STATE)
    } else if editor
        .session
        .course
        .slide(&editor.selection.slide)
        .is_none()
    {
        Err("Select a slide first")
    } else {
        Ok(())
    }
}

impl Editor {
    /// True while the canvas edits the original of a component.
    #[must_use]
    pub fn is_component_view(&self) -> bool {
        self.ui.master_view
            && !self.ui.feedback_layouts_view
            && self
                .session
                .course
                .component(&self.selection.slide)
                .is_some()
    }

    /// Edit the original of a component.
    pub fn enter_component_view(&mut self, component: &str) {
        if self.session.course.component(component).is_none() {
            return;
        }
        self.flush_pending_edits();
        if self.ui.master_view {
            self.clear_mode_transients();
        } else {
            self.enter_master_view();
        }
        self.ui.feedback_layouts_view = false;
        self.ui.pending_apply_feedback = None;
        self.ui.components.open = false;
        self.ui.components.editing = Some(component.to_owned());
        self.selection.slide = component.to_owned();
        self.selection.also_slides.clear();
        self.selection.layer = None;
        self.selection.clear_objects();
    }

    /// After a course change: the original being edited may be gone (its creation undone).
    /// Returns whether there is nothing left for Master View to repair.
    pub(crate) fn repair_component_view(&mut self) -> bool {
        if self.is_component_view() {
            return true;
        }
        if self.ui.components.editing.take().is_some() && !self.selected_is_master() {
            self.leave_master_view();
            return true;
        }
        false
    }

    /// Save the selected objects as a component called `name`; they stay as its first copy.
    pub fn create_component(&mut self, name: &str) -> Option<String> {
        self.flush_pending_edits();
        let slide = self.selection.slide.clone();
        let made = self.run(
            "component.create",
            json!({ "slide": slide, "objects": self.selection.ids(), "name": name }),
        )?;
        if let Some(group) = made.get("group").and_then(Json::as_str) {
            let ids: Vec<String> = self
                .session
                .course
                .slide(&slide)
                .map(|s| {
                    s.group_members(group)
                        .iter()
                        .map(|o| o.id.clone())
                        .collect()
                })
                .unwrap_or_default();
            if !ids.is_empty() {
                self.selection.set_many(ids);
            }
        }
        made.get("id").and_then(Json::as_str).map(str::to_owned)
    }

    /// Place a copy of `component` on the slide (and layer) being edited, and select it.
    pub fn insert_component(&mut self, component: &str) -> bool {
        self.flush_pending_edits();
        let mut params = json!({ "component": component, "slide": self.selection.slide });
        if let Some(layer) = &self.selection.layer {
            params["layer"] = json!(layer);
        }
        let Some(placed) = self.run("component.insert", params) else {
            return false;
        };
        let ids: Vec<String> = placed
            .get("ids")
            .and_then(Json::as_array)
            .into_iter()
            .flatten()
            .filter_map(Json::as_str)
            .map(str::to_owned)
            .collect();
        if !ids.is_empty() {
            self.selection.set_many(ids);
        }
        true
    }

    fn component_request(&mut self, request: Request) {
        match request {
            Request::Create => {
                let name = self.ui.components.name.trim().to_owned();
                if self.create_component(&name).is_some() {
                    self.ui.components.name.clear();
                    self.set_status(tl!("Component saved"));
                }
            }
            Request::Insert(id) => {
                if self.insert_component(&id) {
                    self.ui.components.open = false;
                }
            }
            Request::Edit(id) => self.enter_component_view(&id),
            Request::StartRename(id, name) => self.ui.components.rename = Some((id, name)),
            Request::Rename(id, name) => {
                self.ui.components.rename = None;
                let name = name.trim();
                let same = self
                    .session
                    .course
                    .component(&id)
                    .is_none_or(|c| c.title == name);
                if !name.is_empty() && !same {
                    self.run("component.rename", json!({ "component": id, "name": name }));
                }
            }
            Request::Delete(id) => self.ui.components.delete = Some(id),
        }
    }
}

/// Every component with its name and how many copies the course holds.
fn listed(editor: &Editor) -> Vec<(String, String, usize)> {
    let course = &editor.session.course;
    course
        .components
        .iter()
        .map(|c| {
            let copies = course.component_uses(&c.id).iter().map(|(_, n)| n).sum();
            (c.id.clone(), c.title.clone(), copies)
        })
        .collect()
}

/// Draw the Components window and its delete question.
pub fn show(editor: &mut Editor, ctx: &egui::Context) {
    show_delete_question(editor, ctx);
    if !editor.ui.components.open || editor.ui.components.delete.is_some() {
        return;
    }
    let mut open = true;
    let mut close = false;
    let mut request = None;
    let selected = editor.selection.ids().len();
    let list = listed(editor);
    let can_place = available(editor).is_ok();
    let here = editor.selection.slide.clone();
    let course = &editor.session.course;
    // A component cannot hold itself: placing one of these in the original being edited
    // would be refused.
    let loops: Vec<bool> = list
        .iter()
        .map(|(id, _, _)| course.component(&here).is_some() && course.component_contains(id, &here))
        .collect();
    let state = &mut editor.ui.components;
    Dialog::new(
        tl!("Components"),
        egui::Id::unique(("coursecraft_dialog", "Components")),
    )
    .open(&mut open)
    .close_on_escape(state.rename.is_none())
    .width(crate::dialog::DIALOG_MEDIUM)
    .show_with_footer(ctx, |dialog| {
        dialog.body(|ui| {
            section(ui, tl!("Save the selection as a component"));
            ui.horizontal(|ui| {
                let named = !state.name.trim().is_empty();
                let field = crate::widgets::text_field_sized(
                    ui,
                    [260.0, coursecraft_render::CONTROL_COMPACT],
                    TextEdit::singleline(&mut state.name)
                        .id_salt("component_name")
                        .char_limit(MAX_NAME_CHARS)
                        .hint_text(crate::widgets::hint_text(ui, tl!("Name")))
                        .align(crate::i18n::text_edit_align()),
                );
                let ready = named && selected > 0 && can_place;
                let enter =
                    field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && ready;
                let clicked = ui
                    .add_enabled(ready, egui::Button::new(tl!("Save component")))
                    .on_disabled_hover_text(if selected == 0 {
                        tl!("Select the objects on the slide first")
                    } else {
                        tl!("Type a name first")
                    })
                    .clicked();
                if enter || clicked {
                    request = Some(Request::Create);
                }
            });
            help(
                ui,
                tl!("The objects stay on the slide as its first copy. Every copy follows the original, and keeps what you change in it."),
            );

            section(ui, tl!("Components of this course"));
            if list.is_empty() {
                ui.label(
                    RichText::new(tl!("No components yet."))
                        .color(coursecraft_render::palette(ui.ctx()).text_secondary),
                );
            }
            for ((id, name, copies), loops) in list.iter().zip(&loops) {
                ui.push_id(id, |ui| {
                    if let Some(wanted) =
                        component_row(ui, state, id, name, *copies, can_place && !loops)
                    {
                        request = Some(wanted);
                    }
                });
            }
        });
        close = dialog.actions(Actions::close()).is_some();
    });
    if !open || close {
        editor.ui.components.open = false;
        editor.ui.components.rename = None;
    }
    if let Some(request) = request {
        editor.component_request(request);
    }
}

/// One component of the window's list: its name, its copies, and what can be done with it.
fn component_row(
    ui: &mut Ui,
    state: &mut ComponentsUi,
    id: &str,
    name: &str,
    copies: usize,
    can_place: bool,
) -> Option<Request> {
    let mut request = None;
    ui.horizontal(|ui| {
        if let Some((renamed, draft)) = &mut state.rename
            && renamed.as_str() == id
        {
            let field = crate::widgets::text_field_sized(
                ui,
                [200.0, coursecraft_render::CONTROL_COMPACT],
                TextEdit::singleline(draft)
                    .id_salt("component_rename")
                    .char_limit(MAX_NAME_CHARS)
                    .align(crate::i18n::text_edit_align()),
            );
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                request = Some(Request::Rename(id.to_owned(), String::new()));
            } else if field.lost_focus() {
                // Escape leaves the name as it was: an empty one is not applied.
                let kept = ui.input(|i| i.key_pressed(egui::Key::Escape));
                let name = if kept { String::new() } else { draft.clone() };
                request = Some(Request::Rename(id.to_owned(), name));
            } else if !field.has_focus() {
                field.request_focus();
            }
        } else {
            ui.add(egui::Label::new(RichText::new(name).strong()).truncate());
        }
        ui.label(
            RichText::new(crate::i18n::trn_count(copies, "{n} copy", "{n} copies"))
                .color(coursecraft_render::palette(ui.ctx()).text_secondary)
                .size(coursecraft_render::SIZE_CAPTION),
        );
    });
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(can_place, egui::Button::new(tl!("Insert copy")))
            .on_disabled_hover_text(tl!("A component cannot be placed in itself"))
            .clicked()
        {
            request = Some(Request::Insert(id.to_owned()));
        }
        if ui.button(tl!("Edit original")).clicked() {
            request = Some(Request::Edit(id.to_owned()));
        }
        if ui.button(tl!("Rename")).clicked() {
            request = Some(Request::StartRename(id.to_owned(), name.to_owned()));
        }
        if ui.button(tl!("Delete…")).clicked() {
            request = Some(Request::Delete(id.to_owned()));
        }
    });
    ui.add_space(coursecraft_render::SPACE_SM);
    request
}

/// Asks what happens to the copies before deleting a component.
fn show_delete_question(editor: &mut Editor, ctx: &egui::Context) {
    let Some(id) = editor.ui.components.delete.clone() else {
        return;
    };
    let Some(name) = editor
        .session
        .course
        .component(&id)
        .map(|c| c.title.clone())
    else {
        editor.ui.components.delete = None;
        return;
    };
    let copies: usize = editor
        .session
        .course
        .component_uses(&id)
        .iter()
        .map(|(_, n)| n)
        .sum();
    let (message, actions) = if copies == 0 {
        (
            crate::i18n::translate_with(
                "Delete “{name}”? No slide uses it. You can undo this.",
                &[("name", &name)],
            ),
            Actions::new()
                .cancel(tl!("Cancel"))
                .danger(tl!("Delete component")),
        )
    } else {
        let count = crate::i18n::trn_count(copies, "{n} copy", "{n} copies");
        (
            crate::i18n::translate_with(
                "Delete “{name}”? The course holds {copies}. Keep them as ordinary objects, or delete them too. You can undo this.",
                &[("name", &name), ("copies", &count)],
            ),
            Actions::new()
                .cancel(tl!("Cancel"))
                .other(tl!("Delete the copies too"))
                .danger(tl!("Delete, keep the copies")),
        )
    };
    let answer = crate::dialog::confirm(
        ctx,
        egui::Id::unique(("coursecraft_dialog", "Delete component")),
        tl!("Delete component"),
        &message,
        actions,
    );
    let copies = match answer {
        None => return,
        Some(Action::Cancel) => None,
        Some(Action::Primary) => Some("keep"),
        Some(Action::Other(_)) => Some("delete"),
    };
    editor.ui.components.delete = None;
    if let Some(copies) = copies {
        editor.flush_pending_edits();
        editor.run(
            "component.delete",
            json!({ "component": id, "copies": copies }),
        );
    }
}

/// The left panel while the original of a component is edited.
pub fn show_panel(editor: &mut Editor, ui: &mut Ui) {
    egui::Frame::NONE
        .inner_margin(egui::Margin::same(coursecraft_render::PANEL_MARGIN as i8))
        .show(ui, |ui| panel_contents(editor, ui));
}

fn panel_contents(editor: &mut Editor, ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    let close = ui.add_sized(
        [ui.available_width().max(1.0), 30.0],
        egui::Button::new(
            RichText::new(tl!("Close component"))
                .color(p.accent_text)
                .size(coursecraft_render::SIZE_BODY),
        ),
    );
    if close.clicked() {
        editor.leave_master_view();
        return;
    }
    ui.add_space(8.0);
    ui.label(
        RichText::new(tl!("Components"))
            .color(p.text_secondary)
            .size(coursecraft_render::SIZE_CAPTION)
            .strong(),
    );
    ui.add_space(4.0);
    let mut pick = None;
    egui::ScrollArea::vertical()
        .id_salt("components_panel")
        .show(ui, |ui| {
            for component in &editor.session.course.components {
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), Sense::click());
                let fill = if component.id == editor.selection.slide {
                    p.accent_subtle
                } else if resp.hovered() {
                    p.hover
                } else {
                    p.input
                };
                ui.painter().rect_filled(rect, 4.0, fill);
                ui.painter().with_clip_rect(rect).text(
                    rect.left_center() + egui::vec2(10.0, 0.0),
                    Align2::LEFT_CENTER,
                    component.title.as_str(),
                    FontId::proportional(coursecraft_render::SIZE_BODY),
                    p.text,
                );
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, component.title.clone())
                });
                if resp.clicked() {
                    pick = Some(component.id.clone());
                }
                ui.add_space(2.0);
            }
            ui.add_space(8.0);
            ui.label(
                RichText::new(tl!(
                    "Every copy follows what you change here, and keeps its own differences."
                ))
                .color(p.text_secondary)
                .size(coursecraft_render::SIZE_CAPTION),
            );
        });
    if let Some(id) = pick {
        editor.enter_component_view(&id);
    }
}

/// What `ids` on `slide_id` have of their own, compared again only when something changed.
fn differences(editor: &mut Editor, slide_id: &str, ids: &[String]) -> Differences {
    let revision = editor.session.revision;
    if let Some((at, slide, of, known)) = &editor.ui.components.differences
        && *at == revision
        && slide == slide_id
        && of == ids
    {
        return known.clone();
    }
    let course = &editor.session.course;
    let Some(slide) = course.slide(slide_id) else {
        return Vec::new();
    };
    let each: Vec<(&String, Vec<ComponentAspect>)> = ids
        .iter()
        .map(|id| (id, course.component_differences(slide, id)))
        .collect();
    let found: Differences = ComponentAspect::ALL
        .into_iter()
        .map(|aspect| {
            let with = each
                .iter()
                .filter(|(_, own)| own.contains(&aspect))
                .map(|(id, _)| (*id).clone())
                .collect();
            (aspect, with)
        })
        .filter(|(_, with): &(_, Vec<String>)| !with.is_empty())
        .collect();
    editor.ui.components.differences =
        Some((revision, slide_id.to_owned(), ids.to_vec(), found.clone()));
    found
}

/// Whether the triggers of copy `group` differ from the component's, compared again only when
/// something changed.
fn triggers_differ(editor: &mut Editor, slide_id: &str, group: &str) -> bool {
    let revision = editor.session.revision;
    if let Some((at, slide, of, known)) = &editor.ui.components.own_triggers
        && *at == revision
        && slide == slide_id
        && of == group
    {
        return *known;
    }
    let course = &editor.session.course;
    let differ = course
        .slide(slide_id)
        .is_some_and(|slide| course.component_triggers_differ(slide, group));
    editor.ui.components.own_triggers =
        Some((revision, slide_id.to_owned(), group.to_owned(), differ));
    differ
}

/// Properties › Object › Component: what the selected copy follows, and what is its own.
pub(crate) fn show_section(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let Some((group, component)) = selected_copy(editor) else {
        return;
    };
    let slide_id = editor.selection.slide.clone();
    let ids = editor.selection.ids();
    let differs = differences(editor, &slide_id, &ids);
    let triggers_differ = triggers_differ(editor, &slide_id, &group);
    let course = &editor.session.course;
    let Some(slide) = course.slide(&slide_id) else {
        return;
    };
    let Some(name) = course.component(&component).map(|c| c.title.clone()) else {
        return;
    };
    // Every selected object is in the group, so the same number means the whole copy.
    let whole = slide.group_members(&group).len() == ids.len();
    let own_triggers = whole && triggers_differ;
    let missing = slide
        .component_copies
        .iter()
        .find(|copy| copy.group == group)
        .is_some_and(|copy| copy.parts.values().any(String::is_empty));

    ui.label(RichText::new(&name).strong());
    if differs.is_empty() && !own_triggers && !(whole && missing) {
        ui.label(
            RichText::new(tl!("The same as the component."))
                .color(coursecraft_render::palette(ui.ctx()).text_secondary),
        );
    }
    let mut steps: Vec<(String, Json)> = Vec::new();
    for (aspect, with) in &differs {
        let label = aspect_label(*aspect);
        ui.horizontal_wrapped(|ui| {
            ui.label(label);
            let same = ui.button(tl!("Same as the component"));
            same.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    true,
                    format!("{label}: {}", tl!("Same as the component")),
                )
            });
            if same.clicked() {
                // One undo step for every selected object.
                steps = with
                    .iter()
                    .map(|id| {
                        (
                            "component.reset".to_owned(),
                            json!({
                                "slide": slide_id,
                                "group": group,
                                "object": id,
                                "aspects": [aspect],
                            }),
                        )
                    })
                    .collect();
            }
        });
    }
    if own_triggers {
        ui.label(tl!("Own triggers")).on_hover_text(tl!(
            "Triggers of the component were changed or deleted in this copy"
        ));
    }
    let mut edit = false;
    ui.horizontal_wrapped(|ui| {
        if whole
            && (missing || own_triggers || !differs.is_empty())
            && ui
                .button(tl!("Reset the whole copy"))
                .on_hover_text(tl!(
                    "Make everything the same as the component again: the objects deleted from this copy come back, and so do the component's triggers"
                ))
                .clicked()
        {
            actions_to_run.push((
                "component.reset",
                json!({ "slide": slide_id, "group": group }),
            ));
        }
        edit = ui.button(tl!("Edit original")).clicked();
        if ui
            .button(tl!("Detach"))
            .on_hover_text(tl!(
                "Make this copy ordinary objects that no longer follow the component"
            ))
            .clicked()
        {
            actions_to_run.push((
                "component.detach",
                json!({ "slide": slide_id, "group": group }),
            ));
        }
    });
    if !steps.is_empty() {
        editor.flush_pending_edits();
        editor.run_batch_named(Some(tl!("Same as the component")), &steps);
    }
    if edit {
        editor.enter_component_view(&component);
    }
}
