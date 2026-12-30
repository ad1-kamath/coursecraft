//! The Player window's Resources and Glossary lists.
//!
//! Rows hold local text buffers that resync from the course whenever it
//! changes. Edits commit through the `resource.*` and `glossary.*` commands.

use coursecraft_course::{Course, ResourceTarget};
use coursecraft_render::Icon;
use egui::{Response, TextEdit, Ui};
use serde_json::{Value as Json, json};

/// One resource row's buffers.
#[derive(Debug, Clone, PartialEq, Default)]
struct ResourceRow {
    id: String,
    title: String,
    is_file: bool,
    url: String,
    src: String,
}

/// One glossary row's buffers.
#[derive(Debug, Clone, PartialEq, Default)]
struct GlossaryRow {
    id: String,
    term: String,
    definition: String,
}

/// Buffers for both lists.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResourceBuffers {
    resources: Vec<ResourceRow>,
    glossary: Vec<GlossaryRow>,
}

/// What the section asks the editor to do after the frame.
#[derive(Debug, Default)]
pub struct ResourceActions {
    /// Engine commands to run, in order.
    pub runs: Vec<(&'static str, Json)>,
    /// A resource id whose file should be chosen.
    pub pick_file: Option<String>,
}

fn is_glossary_sorted(rows: &[GlossaryRow]) -> bool {
    rows.windows(2).all(|w| {
        let a = &w[0];
        let b = &w[1];
        a.term
            .to_lowercase()
            .cmp(&b.term.to_lowercase())
            .then_with(|| a.term.cmp(&b.term))
            .then_with(|| a.id.cmp(&b.id))
            != std::cmp::Ordering::Greater
    })
}

fn committed(response: &Response, ui: &Ui) -> bool {
    response.lost_focus() || (response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
}

impl ResourceBuffers {
    /// Copy the lists from the course.
    pub fn sync(&mut self, course: &Course) {
        self.resources = course
            .resources
            .iter()
            .map(|resource| {
                let (is_file, url, src) = match &resource.target {
                    ResourceTarget::Url { url } => (false, url.clone(), String::new()),
                    ResourceTarget::File { src } => (true, String::new(), src.clone()),
                };
                ResourceRow {
                    id: resource.id.clone(),
                    title: resource.title.clone(),
                    is_file,
                    url,
                    src,
                }
            })
            .collect();
        self.glossary = course
            .glossary
            .iter()
            .map(|entry| GlossaryRow {
                id: entry.id.clone(),
                term: entry.term.clone(),
                definition: entry.definition.clone(),
            })
            .collect();
    }

    /// Texts typed but not yet committed, as commands against `course`.
    pub(crate) fn pending(&self, course: &Course) -> Vec<(&'static str, Json)> {
        let mut runs = Vec::new();
        for row in &self.resources {
            let Some(saved) = course.resources.iter().find(|r| r.id == row.id) else {
                continue;
            };
            let title = row.title.trim();
            if !title.is_empty() && title != saved.title {
                runs.push(("resource.update", json!({ "id": row.id, "title": title })));
            }
            if let ResourceTarget::Url { url } = &saved.target
                && !row.is_file
                && row.url.trim() != url
            {
                runs.push((
                    "resource.update",
                    json!({ "id": row.id, "target": { "kind": "url", "url": row.url.trim() } }),
                ));
            }
        }
        for row in &self.glossary {
            let Some(saved) = course.glossary.iter().find(|g| g.id == row.id) else {
                continue;
            };
            let term = row.term.trim();
            if !term.is_empty() && term != saved.term {
                runs.push(("glossary.update", json!({ "id": row.id, "term": term })));
            }
            if row.definition != saved.definition {
                runs.push((
                    "glossary.update",
                    json!({ "id": row.id, "definition": row.definition }),
                ));
            }
        }
        runs
    }

    /// True when any resource or glossary text buffer differs from `course`, including cleared required fields.
    #[must_use]
    pub(crate) fn has_uncommitted(&self, course: &Course) -> bool {
        for row in &self.resources {
            let Some(saved) = course.resources.iter().find(|r| r.id == row.id) else {
                continue;
            };
            if row.title.trim() != saved.title {
                return true;
            }
            if let ResourceTarget::Url { url } = &saved.target
                && !row.is_file
                && row.url.trim() != url
            {
                return true;
            }
        }
        for row in &self.glossary {
            let Some(saved) = course.glossary.iter().find(|g| g.id == row.id) else {
                continue;
            };
            if row.term.trim() != saved.term || row.definition != saved.definition {
                return true;
            }
        }
        false
    }

    /// Draw the resources list.
    pub(crate) fn show_resources(&mut self, ui: &mut Ui) -> ResourceActions {
        let mut actions = ResourceActions::default();
        self.resource_rows(ui, &mut actions);
        actions
    }

    /// Draw the glossary list.
    pub(crate) fn show_glossary(&mut self, ui: &mut Ui) -> ResourceActions {
        let mut actions = ResourceActions::default();
        self.glossary_rows(ui, &mut actions);
        actions
    }

    fn resource_rows(&mut self, ui: &mut Ui, actions: &mut ResourceActions) {
        let count = self.resources.len();
        for (index, row) in self.resources.iter_mut().enumerate() {
            show_resource_row(ui, row, index, count, actions);
        }
        if ui.button(crate::tl!("Add resource")).clicked() {
            actions.runs.push((
                "resource.add",
                json!({
                    "title": "New resource",
                    "target": { "kind": "url", "url": "https://example.com" }
                }),
            ));
        }
    }

    fn glossary_rows(&mut self, ui: &mut Ui, actions: &mut ResourceActions) {
        let count = self.glossary.len();
        for (index, row) in self.glossary.iter_mut().enumerate() {
            show_glossary_row(ui, row, index, count, actions);
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(crate::tl!("Add term")).clicked() {
                actions
                    .runs
                    .push(("glossary.add", json!({ "term": "New term" })));
            }
            let sorted = is_glossary_sorted(&self.glossary);
            let can_sort = self.glossary.len() >= 2 && !sorted;
            let sort_tooltip = if self.glossary.len() < 2 {
                crate::tl!("Add at least two terms to sort")
            } else if sorted {
                crate::tl!("Glossary is already sorted A–Z")
            } else {
                crate::tl!("Sort glossary terms alphabetically (A–Z)")
            };
            if ui
                .add_enabled(can_sort, egui::Button::new(crate::tl!("Sort A–Z")))
                .on_hover_text(sort_tooltip)
                .on_disabled_hover_text(sort_tooltip)
                .clicked()
            {
                actions.runs.push(("glossary.sort", json!({})));
            }
        });
    }
}

fn order_buttons(
    ui: &mut Ui,
    kind: &'static str,
    id: &str,
    index: usize,
    count: usize,
    actions: &mut ResourceActions,
) {
    let (move_id, remove_id) = if kind == "resource" {
        ("resource.move", "resource.remove")
    } else {
        ("glossary.move", "glossary.remove")
    };
    if crate::widgets::icon_button_enabled_reason(
        ui,
        Icon::ArrowUp,
        index > 0,
        crate::tl!("Move up"),
        crate::tl!("Already at the top"),
    )
    .clicked()
    {
        actions
            .runs
            .push((move_id, json!({ "id": id, "to": index.saturating_sub(1) })));
    }
    if crate::widgets::icon_button_enabled_reason(
        ui,
        Icon::ArrowDown,
        index.saturating_add(1) < count,
        crate::tl!("Move down"),
        crate::tl!("Already at the bottom"),
    )
    .clicked()
    {
        actions
            .runs
            .push((move_id, json!({ "id": id, "to": index.saturating_add(1) })));
    }
    if crate::widgets::icon_button_danger(ui, Icon::Trash, true, crate::tl!("Remove")).clicked() {
        actions.runs.push((remove_id, json!({ "id": id })));
    }
}

/// How many buttons end a row's first line.
const ORDER_BUTTONS: u8 = 3;

/// A list entry: a card with the name and the order buttons, then its content.
fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = coursecraft_render::palette(ui.ctx());
    let inner = egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner;
    ui.add_space(coursecraft_render::SPACE_SM);
    inner
}

fn show_resource_row(
    ui: &mut Ui,
    row: &mut ResourceRow,
    index: usize,
    count: usize,
    actions: &mut ResourceActions,
) {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            let title_w = (ui.available_width()
                - crate::widgets::icon_buttons_width(ui, ORDER_BUTTONS))
            .max(80.0);
            let title = crate::widgets::text_field(
                ui,
                TextEdit::singleline(&mut row.title)
                    .align(crate::i18n::text_edit_align())
                    .id_salt(("resource_title", index))
                    .desired_width(title_w)
                    .hint_text(crate::tl!("Title")),
            );
            if committed(&title, ui) && !row.title.trim().is_empty() {
                actions.runs.push((
                    "resource.update",
                    json!({ "id": row.id, "title": row.title.trim() }),
                ));
            }
            order_buttons(ui, "resource", &row.id, index, count, actions);
        });
        ui.horizontal(|ui| {
            let mut is_file = row.is_file;
            crate::widgets::styled_combo(ui, ("resource_kind", index), 60.0)
                .selected_text(if is_file {
                    crate::tl!("File")
                } else {
                    crate::tl!("Link")
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut is_file, false, crate::tl!("Link"));
                    ui.selectable_value(&mut is_file, true, crate::tl!("File"));
                });
            if is_file != row.is_file {
                if is_file {
                    // The row turns into a file once one is chosen.
                    actions.pick_file = Some(row.id.clone());
                } else {
                    row.is_file = false;
                    actions.runs.push((
                        "resource.update",
                        json!({
                            "id": row.id,
                            "target": { "kind": "url", "url": "https://example.com" }
                        }),
                    ));
                }
            }
            if row.is_file {
                if ui.button(crate::tl!("Choose file…")).clicked() {
                    actions.pick_file = Some(row.id.clone());
                }
                let shown = if row.src.is_empty() {
                    crate::tl!("(none)").to_owned()
                } else {
                    crate::i18n::ltr(&row.src)
                };
                ui.add(egui::Label::new(shown).truncate());
            } else {
                let url_w = (ui.available_width() - 8.0).max(80.0);
                let url = crate::widgets::text_field(
                    ui,
                    TextEdit::singleline(&mut row.url)
                        .align(egui::Align2::LEFT_CENTER)
                        .id_salt(("resource_url", index))
                        .desired_width(url_w)
                        .hint_text("https://…"),
                );
                if committed(&url, ui) {
                    actions.runs.push((
                        "resource.update",
                        json!({
                            "id": row.id,
                            "target": { "kind": "url", "url": row.url.trim() }
                        }),
                    ));
                }
            }
        });
    });
}

fn show_glossary_row(
    ui: &mut Ui,
    row: &mut GlossaryRow,
    index: usize,
    count: usize,
    actions: &mut ResourceActions,
) {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            let term_w = (ui.available_width()
                - crate::widgets::icon_buttons_width(ui, ORDER_BUTTONS))
            .max(80.0);
            let term = crate::widgets::text_field(
                ui,
                TextEdit::singleline(&mut row.term)
                    .align(crate::i18n::text_edit_align())
                    .id_salt(("glossary_term", index))
                    .desired_width(term_w)
                    .hint_text(crate::tl!("Term")),
            );
            if committed(&term, ui) && !row.term.trim().is_empty() {
                actions.runs.push((
                    "glossary.update",
                    json!({ "id": row.id, "term": row.term.trim() }),
                ));
            }
            order_buttons(ui, "glossary", &row.id, index, count, actions);
        });
        let definition = crate::widgets::text_field(
            ui,
            TextEdit::multiline(&mut row.definition)
                .id_salt(("glossary_definition", index))
                .desired_width((ui.available_width() - 8.0).max(80.0))
                .desired_rows(2)
                .hint_text(crate::tl!("Definition")),
        );
        // Enter adds a line here, so only leaving the field commits it.
        if definition.lost_focus() {
            actions.runs.push((
                "glossary.update",
                json!({ "id": row.id, "definition": row.definition }),
            ));
        }
    });
}
