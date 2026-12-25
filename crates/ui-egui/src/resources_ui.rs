//! Course settings: the "Resources & glossary" section.
//!
//! Rows hold local text buffers that resync from the course whenever it
//! changes. Edits commit through the `resource.*` and `glossary.*` commands.

use coursecraft_course::{Course, ResourceTarget};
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

    /// Draw the section and collect what the author asked for.
    pub fn show(&mut self, ui: &mut Ui, open: bool) -> ResourceActions {
        let mut actions = ResourceActions::default();
        egui::CollapsingHeader::new(
            egui::RichText::new(crate::tl!("Resources & glossary")).heading(),
        )
        .id_salt("course_settings_resources")
        .default_open(false)
        .open(open.then_some(true))
        .show(ui, |ui| self.rows(ui, &mut actions));
        actions
    }

    /// Draw only the resources editor (without a collapsing header).
    pub(crate) fn show_resources(&mut self, ui: &mut Ui) -> ResourceActions {
        let mut actions = ResourceActions::default();
        self.resource_rows(ui, &mut actions);
        actions
    }

    /// Draw only the glossary editor (without a collapsing header).
    pub(crate) fn show_glossary(&mut self, ui: &mut Ui) -> ResourceActions {
        let mut actions = ResourceActions::default();
        self.glossary_rows(ui, &mut actions);
        actions
    }

    fn rows(&mut self, ui: &mut Ui, actions: &mut ResourceActions) {
        ui.label(crate::tl!("Resources"));
        self.resource_rows(ui, actions);
        ui.add_space(6.0);
        ui.label(crate::tl!("Glossary"));
        self.glossary_rows(ui, actions);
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
    let min_btn = egui::vec2(24.0, 24.0);
    if ui
        .add_enabled(index > 0, egui::Button::new("↑").min_size(min_btn))
        .on_hover_text(crate::tl!("Move up"))
        .on_disabled_hover_text(crate::tl!("Already at the top"))
        .clicked()
    {
        actions
            .runs
            .push((move_id, json!({ "id": id, "to": index.saturating_sub(1) })));
    }
    if ui
        .add_enabled(
            index.saturating_add(1) < count,
            egui::Button::new("↓").min_size(min_btn),
        )
        .on_hover_text(crate::tl!("Move down"))
        .on_disabled_hover_text(crate::tl!("Already at the bottom"))
        .clicked()
    {
        actions
            .runs
            .push((move_id, json!({ "id": id, "to": index.saturating_add(1) })));
    }
    if ui
        .add(egui::Button::new("✕").min_size(min_btn))
        .on_hover_text(crate::tl!("Remove"))
        .clicked()
    {
        actions.runs.push((remove_id, json!({ "id": id })));
    }
}

fn show_resource_row(
    ui: &mut Ui,
    row: &mut ResourceRow,
    index: usize,
    count: usize,
    actions: &mut ResourceActions,
) {
    let avail = ui.available_width();
    let title_w = (avail * 0.22).clamp(80.0, 110.0);
    // In a narrow column (Properties › Course) the link takes a line of its own, as wide
    // as the column less the order buttons, rather than an 80 px field that cuts it off.
    let narrow = avail < 360.0;
    let url_w = if narrow {
        (avail - 90.0).max(80.0)
    } else {
        (avail - title_w - crate::widgets::COMBO_MIN_WIDTH - 120.0).clamp(80.0, 150.0)
    };
    ui.horizontal_wrapped(|ui| {
        let title = crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut row.title)
                .align(egui::Align2::LEFT_CENTER)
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
            row.is_file = is_file;
            if is_file {
                actions.pick_file = Some(row.id.clone());
            } else {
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
            ui.add(
                egui::Label::new(if row.src.is_empty() {
                    crate::tl!("(none)")
                } else {
                    row.src.as_str()
                })
                .truncate(),
            );
            if ui.button(crate::tl!("Choose file…")).clicked() {
                actions.pick_file = Some(row.id.clone());
            }
        } else {
            if narrow {
                ui.end_row();
            }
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
        order_buttons(ui, "resource", &row.id, index, count, actions);
    });
}

fn show_glossary_row(
    ui: &mut Ui,
    row: &mut GlossaryRow,
    index: usize,
    count: usize,
    actions: &mut ResourceActions,
) {
    let avail = ui.available_width();
    let term_w = avail.min(110.0);
    let def_w = (avail - 8.0).clamp(80.0, 190.0);
    ui.horizontal_wrapped(|ui| {
        let term = crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut row.term)
                .align(egui::Align2::LEFT_CENTER)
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
        let definition = crate::widgets::text_field(
            ui,
            TextEdit::multiline(&mut row.definition)
                .id_salt(("glossary_definition", index))
                .desired_width(def_w)
                .desired_rows(2)
                .hint_text(crate::tl!("Definition")),
        );
        if committed(&definition, ui) {
            actions.runs.push((
                "glossary.update",
                json!({ "id": row.id, "definition": row.definition }),
            ));
        }
        order_buttons(ui, "glossary", &row.id, index, count, actions);
    });
}
