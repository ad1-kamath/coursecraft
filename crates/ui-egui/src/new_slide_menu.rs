//! The New Slide menu and the Question menu, shared by the ribbon, the toolbar and the
//! slides panel.
//!
//! New Slide is one gallery of small pictures: the course's own layouts, then the basic
//! layouts the course has no like of. Slide designs, questions, imports and saved templates
//! follow as submenus, so the menu fits a small window.

use coursecraft_course::{Course, PlaceholderKind, builtin_design_key};
use coursecraft_render::{palette, small};
use egui::{Align2, FontId, Sense, Ui, vec2};
use serde_json::{Value as Json, json};

use crate::design_gallery::{BASIC, DesignEntry, TileLook};
use crate::insert_slide_dialog::{BUILTIN_LAYOUTS, GRADED_KINDS, InsertSlideFilter, SURVEY_KINDS};
use crate::{Editor, EditorRequest, QuietTone, quiet_button};

/// A gallery tile's width: three in a row leave the slide in view on a small screen.
const TILE_W: f32 = 136.0;
/// Room kept for the menu's other entries and the ribbon above it.
const OTHER_ROWS_H: f32 = 370.0;

/// The question kinds under Graded, Survey and Custom, then the dialog that shows them all.
pub(crate) fn question_menu(editor: &mut Editor, ui: &mut Ui) {
    let height = (ui.ctx().content_rect().height() - 200.0).max(160.0);
    let mut picked = None;
    egui::ScrollArea::vertical()
        .id_salt("question_menu")
        .max_height(height)
        .show(ui, |ui| {
            for (heading, kinds) in [
                (tl!("Graded"), &GRADED_KINDS[..]),
                (tl!("Survey"), &SURVEY_KINDS[..]),
                (tl!("Custom"), &[coursecraft_course::QuestionKind::Freeform]),
            ] {
                ui.label(small(heading).strong());
                for &kind in kinds {
                    if ui
                        .button(tl!(crate::question::question_kind_name(kind)))
                        .clicked()
                    {
                        picked = Some(kind);
                    }
                }
            }
        });
    ui.separator();
    if ui.button(tl!("Browse questions…")).clicked() {
        crate::insert_slide_dialog::open(editor, InsertSlideFilter::Graded);
        ui.close();
    }
    if let Some(kind) = picked {
        crate::toolbar::insert_question(editor, kind);
        ui.close();
    }
}

/// What a layout offers, told from its places so that its name and language do not matter.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Shape {
    title: bool,
    /// Text places tall enough for body text (a subtitle is not).
    bodies: usize,
    other_text: usize,
    pictures: usize,
}

fn shape(course: &Course, layout: &str) -> Shape {
    let tall = course.slide_size.h as f32 * 0.35;
    let mut out = Shape::default();
    for place in course.design_places(layout) {
        match place.placeholder {
            Some(PlaceholderKind::Title) => out.title = true,
            Some(PlaceholderKind::Text | PlaceholderKind::Content) if place.frame.h > tall => {
                out.bodies += 1;
            }
            Some(PlaceholderKind::Text | PlaceholderKind::Content) => out.other_text += 1,
            Some(PlaceholderKind::Picture | PlaceholderKind::Media) => out.pictures += 1,
            None => {}
        }
    }
    out
}

/// Whether a layout of this shape does the work of basic layout `slug`.
fn stands_for(shape: Shape, slug: &str) -> bool {
    match slug {
        "blank" => shape == Shape::default(),
        "title" => shape.title && shape.bodies == 0 && shape.pictures == 0,
        "title_content" => shape.title && shape.bodies == 1 && shape.pictures == 0,
        "two_columns" => shape.title && shape.bodies >= 2 && shape.pictures == 0,
        "picture_text" => shape.pictures > 0 && shape.bodies + shape.other_text > 0,
        _ => false,
    }
}

/// The gallery's tiles: the course's own layouts by master, then the basic layouts none of
/// them stands for. Built-in slide designs the course uses stay under Slide designs.
pub(crate) fn gallery_entries(course: &Course) -> Vec<DesignEntry> {
    let entry = |id: String, name: String, group: String, builtin: bool| DesignEntry {
        layout: id.clone(),
        id,
        english_name: name.clone(),
        name,
        group,
        english_group: "",
        builtin,
    };
    let groups = crate::slides::layout_groups(course);
    let several = groups.len() > 1;
    let mut out = Vec::new();
    for group in groups {
        let (master, title) = group.master;
        let heading = if several {
            title.clone()
        } else {
            tl!("Layouts in this course").to_owned()
        };
        let before = out.len();
        for (id, name) in group.layouts {
            if builtin_design_key(&id).is_none() {
                out.push(entry(id, name, heading.clone(), false));
            }
        }
        if out.len() == before {
            out.push(entry(master, title, heading, false));
        }
    }
    let shapes: Vec<Shape> = out.iter().map(|e| shape(course, &e.layout)).collect();
    for (slug, name, _) in BUILTIN_LAYOUTS {
        // The question layout is the Question menu's Multiple choice.
        if slug != "question" && !shapes.iter().any(|s| stands_for(*s, slug)) {
            out.push(entry(
                format!("{BASIC}{slug}"),
                tl!(name).to_owned(),
                tl!("Basic layouts").to_owned(),
                true,
            ));
        }
    }
    out
}

/// Draw `entries` as pictures, `columns` wide, and return the id of the one clicked.
fn gallery(
    editor: &mut Editor,
    ui: &mut Ui,
    entries: &[DesignEntry],
    columns: usize,
) -> Option<String> {
    let layout = crate::design_gallery::grid(entries, columns, TILE_W);
    let (all, _) = ui.allocate_exact_size(layout.size, Sense::hover());
    let color = palette(ui.ctx()).text_secondary;
    for (at, text) in &layout.headings {
        ui.painter().text(
            all.min + at.to_vec2() + vec2(0.0, 2.0),
            Align2::LEFT_TOP,
            text,
            FontId::proportional(12.0),
            color,
        );
    }
    let mut picked = None;
    for (entry, rect) in entries.iter().zip(&layout.tiles) {
        let id = ui.scope_id().with(("new_slide_layout", &entry.id));
        let rect = rect.translate(all.min.to_vec2());
        let look = TileLook {
            schematic: true,
            ..TileLook::default()
        };
        if crate::design_gallery::draw_tile(editor, ui, rect, id, entry, look).clicked() {
            picked = Some(entry.id.clone());
        }
    }
    picked
}

fn columns_for(width: f32) -> usize {
    if width >= 1050.0 {
        3
    } else if width >= 700.0 {
        2
    } else {
        1
    }
}

/// The New Slide menu's contents.
pub(crate) fn show(editor: &mut Editor, ui: &mut Ui) {
    let current = editor.selection.slide.clone();
    let course = &editor.session.course;
    let after = course.slides().any(|s| s.id == current).then_some(current);
    let scene = course
        .scenes
        .iter()
        .find(|scene| scene.slides.iter().any(|s| Some(&s.id) == after.as_ref()))
        .or_else(|| course.scenes.first())
        .map(|scene| scene.id.clone());
    let placed = |mut params: Json| {
        if let Some(after) = &after {
            params["after"] = json!(after);
        }
        if let Some(scene) = &scene {
            params["scene"] = json!(scene);
        }
        params
    };
    let mut add: Option<(&'static str, Json)> = None;

    let content = ui.ctx().content_rect();
    let entries = gallery_entries(course);
    let columns = columns_for(content.width()).min(entries.len().max(1));
    let picked = egui::ScrollArea::vertical()
        .id_salt("new_slide_gallery")
        .max_height((content.height() - OTHER_ROWS_H).clamp(120.0, 460.0))
        .show(ui, |ui| gallery(editor, ui, &entries, columns))
        .inner;
    if let Some(id) = picked {
        add = Some(match id.strip_prefix(BASIC) {
            Some(slug) => ("slide.add_from_layout", placed(json!({ "layout": slug }))),
            None => ("slide.add_with_layout", placed(json!({ "layout": id }))),
        });
    }

    ui.separator();
    let mut design = None;
    ui.menu_button(tl!("Slide designs"), |ui| {
        design = egui::ScrollArea::vertical()
            .id_salt("layout_popup_designs")
            .max_height((content.height() - 160.0).clamp(160.0, 460.0))
            .show(ui, |ui| {
                crate::design_gallery::new_slide_grid(editor, ui, columns_for(content.width()))
            })
            .inner;
    });
    if let Some(design) = design {
        add = Some(("slide.add_with_layout", placed(json!({ "layout": design }))));
    }
    ui.menu_button(tl!("Question"), |ui| question_menu(editor, ui));
    ui.menu_button(tl!("Import"), |ui| import_menu(editor, ui));
    let library = !cfg!(target_arch = "wasm32")
        && editor.file_ops_available
        && editor.library_templates_available;
    if library || !editor.session.course.templates.is_empty() {
        ui.menu_button(tl!("My templates"), |ui| {
            if let Some(step) = templates_menu(editor, ui, library, &after, &scene) {
                add = Some(step);
            }
        });
    }

    ui.separator();
    if ui.button(tl!("Browse all slides & questions…")).clicked() {
        crate::insert_slide_dialog::open(editor, InsertSlideFilter::All);
        ui.close();
    }

    if let Some((command, params)) = add {
        editor.run(command, params);
        ui.close();
    }
}

/// Slides from other files.
fn import_menu(editor: &mut Editor, ui: &mut Ui) {
    if ui.button(tl!("PowerPoint…")).clicked() {
        editor.pending_requests.push(EditorRequest::PickPptx);
        ui.close();
    }
    if ui.button(tl!("SCORM Package…")).clicked() {
        editor.pending_requests.push(EditorRequest::PickScorm);
        ui.close();
    }
    if crate::file_page::desktop_file_ops(editor) && ui.button(tl!("Questions from CSV…")).clicked()
    {
        editor
            .pending_requests
            .push(EditorRequest::ImportQuestionsCsv);
        ui.close();
    }
    if ui.button(tl!("Course from Document…")).clicked() {
        editor.open_document_dialog();
        ui.close();
    }
    if ui.button(tl!("Slides from Outline…")).clicked() {
        editor.open_outline_dialog();
        ui.close();
    }
}

/// The course's saved templates and, on the desktop, the author's library. Returns the
/// command to run.
fn templates_menu(
    editor: &mut Editor,
    ui: &mut Ui,
    library: bool,
    after: &Option<String>,
    scene: &Option<String>,
) -> Option<(&'static str, Json)> {
    let mut add = None;
    if !editor.session.course.templates.is_empty() {
        ui.label(small(tl!("Your templates")).strong());
        let templates = editor.session.course.templates.clone();
        egui::ScrollArea::vertical()
            .max_height(200.0)
            .id_salt("layout_popup_templates")
            .show(ui, |ui| {
                for template in &templates {
                    ui.horizontal(|ui| {
                        if ui.button(&template.title).clicked() {
                            let mut params = json!({ "template": template.id });
                            if let Some(after) = after {
                                params["after"] = json!(after);
                            }
                            if let Some(scene) = scene {
                                params["scene"] = json!(scene);
                            }
                            add = Some(("template.add_slide", params));
                        }
                        if library
                            && quiet_button(ui, tl!("Save to my library"), QuietTone::Accent, true)
                                .clicked()
                        {
                            editor
                                .pending_requests
                                .push(EditorRequest::SaveTemplateToLibrary {
                                    template_id: template.id.clone(),
                                });
                            ui.close();
                        }
                        if quiet_button(ui, tl!("Delete"), QuietTone::Danger, true).clicked() {
                            add = Some(("template.delete", json!({ "template": template.id })));
                        }
                    });
                }
            });
    }
    if !library {
        return add;
    }
    ui.label(small(tl!("My library")).strong());
    if editor.library_templates.is_empty() {
        ui.label(coursecraft_render::design::caption(tl!(
            "No saved templates yet."
        )));
        return add;
    }
    let saved = editor.library_templates.clone();
    egui::ScrollArea::vertical()
        .max_height(200.0)
        .id_salt("layout_popup_library_templates")
        .show(ui, |ui| {
            for template in &saved {
                ui.horizontal(|ui| library_row(editor, ui, template, after, scene));
            }
        });
    add
}

/// One template of the library, with its delete and the question that comes first.
fn library_row(
    editor: &mut Editor,
    ui: &mut Ui,
    template: &crate::LibraryTemplateEntry,
    after: &Option<String>,
    scene: &Option<String>,
) {
    if ui.button(&template.title).clicked() {
        editor
            .pending_requests
            .push(EditorRequest::InsertLibraryTemplate {
                id: template.id.clone(),
                scene: scene.clone(),
                after: after.clone(),
            });
        editor.ui.confirm_delete_library_template = None;
        ui.close();
    }
    let asking = editor.ui.confirm_delete_library_template.as_deref() == Some(template.id.as_str());
    if !asking {
        if quiet_button(ui, tl!("Delete"), QuietTone::Danger, true).clicked() {
            editor.ui.confirm_delete_library_template = Some(template.id.clone());
        }
        return;
    }
    if quiet_button(ui, tl!("Confirm"), QuietTone::Danger, true).clicked() {
        editor
            .pending_requests
            .push(EditorRequest::DeleteLibraryTemplate {
                id: template.id.clone(),
            });
        editor.ui.confirm_delete_library_template = None;
        ui.close();
    }
    if quiet_button(ui, tl!("Cancel"), QuietTone::Secondary, true).clicked() {
        editor.ui.confirm_delete_library_template = None;
    }
}
