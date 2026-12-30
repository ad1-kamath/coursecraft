//! The Player window's editor of the author's own menu: an outline of slides, headings
//! and links that does not follow the scenes.
//!
//! Rows hold local text buffers that resync from the course whenever it changes. Edits
//! commit through the `menu.*` commands.

use std::collections::HashMap;

use coursecraft_course::{Course, MAX_MENU_LEVEL, MenuEntry, NavMode, PlayerMenu, Slide};
use coursecraft_render::{Icon, SPACE_SM, SPACE_XS};
use egui::{Response, TextEdit, Ui};
use serde_json::{Value as Json, json};

use crate::course_settings::nav_mode_label;
use crate::dialog::{help, intro, section};

/// An engine command to run, with its parameters.
type Run = (&'static str, Json);

/// One entry's text buffers.
#[derive(Debug, Clone, PartialEq, Default)]
struct Row {
    id: String,
    title: String,
    url: String,
}

/// Buffers for the entries of the menu.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MenuBuffers {
    rows: Vec<Row>,
}

fn committed(response: &Response, ui: &Ui) -> bool {
    response.lost_focus() || (response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
}

/// The change to an entry's title, unless there is none or it cannot be saved: a heading
/// and a link need one.
fn title_edit(row: &Row, saved: &MenuEntry) -> Option<Run> {
    let title = row.title.trim();
    (title != saved.title && (!title.is_empty() || saved.slide.is_some()))
        .then(|| ("menu.entry_update", json!({ "id": row.id, "title": title })))
}

fn url_edit(row: &Row, saved: &MenuEntry) -> Option<Run> {
    let url = row.url.trim();
    saved
        .url
        .as_deref()
        .is_some_and(|old| old != url)
        .then(|| ("menu.entry_update", json!({ "id": row.id, "url": url })))
}

/// Where Move up and Move down put the entry at `index`, as `menu.entry_move` counts.
/// An entry passes the one before or after it with all that is under it; the first and
/// last of a group go into the group before or after.
fn moves(menu: &PlayerMenu, index: usize) -> (Option<usize>, Option<usize>) {
    let Some(level) = menu.entries.get(index).map(|entry| entry.level) else {
        return (None, None);
    };
    let up = menu
        .entries
        .iter()
        .take(index)
        .rposition(|entry| entry.level <= level);
    let end = menu.end_of(index);
    let size = end.saturating_sub(index);
    let down = menu.entries.get(end).map(|next| {
        let past = if next.level == level {
            menu.end_of(end)
        } else {
            end.saturating_add(1)
        };
        past.saturating_sub(size)
    });
    (up, down)
}

/// Whether the entry at `index` can go one level deeper.
fn can_indent(menu: &PlayerMenu, index: usize) -> bool {
    let Some(entry) = menu.entries.get(index) else {
        return false;
    };
    let above = index
        .checked_sub(1)
        .and_then(|above| menu.entries.get(above));
    let deepest = menu
        .entries
        .iter()
        .take(menu.end_of(index))
        .skip(index)
        .map(|entry| entry.level)
        .max();
    above.is_some_and(|above| above.level >= entry.level) && deepest < Some(MAX_MENU_LEVEL)
}

impl MenuBuffers {
    /// Copy the entries from the course.
    pub fn sync(&mut self, course: &Course) {
        self.rows = course
            .menu
            .iter()
            .flat_map(|menu| &menu.entries)
            .map(|entry| Row {
                id: entry.id.clone(),
                title: entry.title.clone(),
                url: entry.url.clone().unwrap_or_default(),
            })
            .collect();
    }

    /// Texts typed but not yet committed, as commands against `course`.
    pub(crate) fn pending(&self, course: &Course) -> Vec<Run> {
        let Some(menu) = &course.menu else {
            return Vec::new();
        };
        self.rows
            .iter()
            .zip(&menu.entries)
            .filter(|(row, saved)| row.id == saved.id)
            .flat_map(|(row, saved)| [title_edit(row, saved), url_edit(row, saved)])
            .flatten()
            .collect()
    }

    /// True when any menu entry buffer differs from `course`, including cleared required titles.
    #[must_use]
    pub(crate) fn has_uncommitted(&self, course: &Course) -> bool {
        let Some(menu) = &course.menu else {
            return false;
        };
        self.rows
            .iter()
            .zip(&menu.entries)
            .filter(|(row, saved)| row.id == saved.id)
            .any(|(row, saved)| {
                row.title.trim() != saved.title
                    || saved
                        .url
                        .as_deref()
                        .is_some_and(|old| old != row.url.trim())
            })
    }

    /// Draw the editor; returns the commands the author's edits ask for.
    pub(crate) fn show(&mut self, ui: &mut Ui, course: &Course) -> Vec<Run> {
        let mut runs = Vec::new();
        let Some(menu) = course.menu_tree() else {
            return runs;
        };
        show_options(ui, menu, &mut runs);
        section(ui, crate::tl!("Entries"));
        intro(
            ui,
            crate::tl!(
                "The menu shows these entries in this order. The slides still play in the order of the scenes."
            ),
        );
        ui.add_space(SPACE_SM);
        let slides: HashMap<&str, &Slide> = course
            .slides()
            .map(|slide| (slide.id.as_str(), slide))
            .collect();
        for (index, (row, entry)) in self.rows.iter_mut().zip(&menu.entries).enumerate() {
            let slide = entry.slide.as_deref().and_then(|id| slides.get(id));
            show_row(ui, slide.copied(), menu, index, row, entry, &mut runs);
        }
        show_add(ui, course, &mut runs);
        runs
    }
}

/// The button that makes a menu of one's own, under the list of scenes and slides.
pub(crate) fn show_create(ui: &mut Ui) -> Option<Run> {
    section(ui, crate::tl!("Your own menu"));
    intro(
        ui,
        crate::tl!(
            "Rename, reorder, group and hide entries, and add headings and links, without changing the scenes."
        ),
    );
    ui.add_space(SPACE_XS);
    ui.button(crate::tl!("Make a menu of your own"))
        .on_hover_text(crate::tl!("Starts from the scenes and slides"))
        .clicked()
        .then(|| ("menu.create", json!({})))
}

fn show_options(ui: &mut Ui, menu: &PlayerMenu, runs: &mut Vec<Run>) {
    section(ui, crate::tl!("Your own menu"));
    let mut numbered = menu.numbered;
    if crate::widgets::checkbox(ui, &mut numbered, crate::tl!("Number the entries")).changed() {
        runs.push(("menu.set", json!({ "numbered": numbered })));
    }
    let mut search = menu.search;
    if crate::widgets::checkbox(ui, &mut search, crate::tl!("Search field")).changed() {
        runs.push(("menu.set", json!({ "search": search })));
    }
    ui.add_space(SPACE_XS);
    if ui
        .button(crate::tl!("Go back to the scenes and slides"))
        .on_hover_text(crate::tl!("Removes your menu and its entries"))
        .clicked()
    {
        runs.push(("menu.remove", json!({})));
    }
}

fn slide_name(slide: &Slide) -> &str {
    let title = slide.title.trim();
    if title.is_empty() { &slide.id } else { title }
}

fn show_add(ui: &mut Ui, course: &Course, runs: &mut Vec<Run>) {
    ui.horizontal_wrapped(|ui| {
        crate::widgets::styled_combo(ui, "menu_add_slide", 120.0)
            .selected_text(crate::tl!("Add a slide"))
            .show_ui(ui, |ui| {
                for slide in course.slides() {
                    if ui.selectable_label(false, slide_name(slide)).clicked() {
                        runs.push(("menu.entry_add", json!({ "slide": slide.id })));
                    }
                }
            });
        if ui.button(crate::tl!("Add a heading")).clicked() {
            runs.push((
                "menu.entry_add",
                json!({ "title": crate::tl!("New heading") }),
            ));
        }
        if ui.button(crate::tl!("Add a link")).clicked() {
            runs.push((
                "menu.entry_add",
                json!({ "title": crate::tl!("New link"), "url": "https://example.com" }),
            ));
        }
    });
    let missing = course.slides_missing_from_menu().len();
    if missing > 0 {
        ui.add_space(SPACE_XS);
        let n = missing.to_string();
        help(
            ui,
            &craft_i18n::fmt(
                crate::tl!("Slides that are not in the menu: {n}"),
                &[("n", n.as_str())],
            ),
        );
        if ui.button(crate::tl!("Add the missing slides")).clicked() {
            runs.push(("menu.add_missing", json!({})));
        }
    }
}

/// Why the entry of a slide with "Hide from navigation" does not show.
const SLIDE_HIDDEN: &str = "The learner does not see this entry: its slide has Hide from navigation on (Properties, Slide).";
/// How far each level is set in.
const INDENT: f32 = 12.0;
/// How many buttons end a row's first line.
const ORDER_BUTTONS: u8 = 5;

fn show_row(
    ui: &mut Ui,
    slide: Option<&Slide>,
    menu: &PlayerMenu,
    index: usize,
    row: &mut Row,
    entry: &MenuEntry,
    runs: &mut Vec<Run>,
) {
    let inset = f32::from(entry.level.min(MAX_MENU_LEVEL)) * INDENT;
    ui.push_id(("menu_entry", entry.id.as_str()), |ui| {
        ui.horizontal(|ui| {
            ui.add_space(inset);
            let hint = slide
                .map_or_else(|| crate::tl!("Title"), slide_name)
                .to_owned();
            let width = (ui.available_width()
                - crate::widgets::icon_buttons_width(ui, ORDER_BUTTONS))
            .max(80.0);
            let title = crate::widgets::text_field(
                ui,
                TextEdit::singleline(&mut row.title)
                    .align(crate::i18n::text_edit_align())
                    .id_salt("title")
                    .desired_width(width)
                    .hint_text(hint),
            );
            if committed(&title, ui) {
                runs.extend(title_edit(row, entry));
            }
            order_buttons(ui, menu, index, entry, runs);
        });
        ui.horizontal_wrapped(|ui| {
            ui.add_space(inset);
            let slide_hidden = slide.is_some_and(|slide| slide.hide_from_menu);
            let mut shown = !entry.hidden && !slide_hidden;
            let show = crate::widgets::checkbox_enabled(
                ui,
                !slide_hidden,
                &mut shown,
                crate::tl!("Show"),
                crate::tl!(SLIDE_HIDDEN),
            );
            if show.changed() {
                runs.push((
                    "menu.entry_update",
                    json!({ "id": entry.id, "hidden": !shown }),
                ));
            }
            if entry.slide.is_some() {
                access_choice(ui, entry, runs);
            } else if entry.url.is_some() {
                let url = crate::widgets::text_field(
                    ui,
                    TextEdit::singleline(&mut row.url)
                        .align(egui::Align2::LEFT_CENTER)
                        .id_salt("url")
                        .desired_width((ui.available_width() - 8.0).max(80.0))
                        .hint_text("https://…"),
                );
                if committed(&url, ui) {
                    runs.extend(url_edit(row, entry));
                }
            } else {
                ui.label(coursecraft_render::small(crate::tl!("Heading")));
            }
        });
        if slide.is_some_and(|slide| slide.hide_from_menu) {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(inset);
                ui.label(coursecraft_render::small(crate::tl!(SLIDE_HIDDEN)));
            });
        }
    });
    ui.add_space(SPACE_SM);
}

fn access_choice(ui: &mut Ui, entry: &MenuEntry, runs: &mut Vec<Run>) {
    let label = |access: Option<NavMode>| {
        access.map_or_else(|| crate::tl!("As the course"), nav_mode_label)
    };
    let mut access = entry.access;
    crate::widgets::styled_combo(ui, "access", 140.0)
        .selected_text(label(access))
        .show_ui(ui, |ui| {
            for choice in [
                None,
                Some(NavMode::Free),
                Some(NavMode::Restricted),
                Some(NavMode::Locked),
            ] {
                ui.selectable_value(&mut access, choice, label(choice));
            }
        })
        .response
        .on_hover_text(crate::tl!("Who can open this slide from the menu"));
    if access != entry.access {
        runs.push((
            "menu.entry_update",
            json!({ "id": entry.id, "access": access }),
        ));
    }
}

fn order_buttons(
    ui: &mut Ui,
    menu: &PlayerMenu,
    index: usize,
    entry: &MenuEntry,
    runs: &mut Vec<Run>,
) {
    let mut button = |ui: &mut Ui, icon: Icon, on: bool, tip: &str, off: &str, run: Run| {
        if crate::widgets::icon_button_enabled_reason(ui, icon, on, tip, off).clicked() {
            runs.push(run);
        }
    };
    let (up, down) = moves(menu, index);
    let move_to = |to: Option<usize>| {
        (
            "menu.entry_move",
            json!({ "id": entry.id, "to": to.unwrap_or(index) }),
        )
    };
    let indent = |by: i8| ("menu.entry_indent", json!({ "id": entry.id, "by": by }));
    button(
        ui,
        Icon::ArrowUp,
        up.is_some(),
        crate::tl!("Move up"),
        crate::tl!("Already at the top"),
        move_to(up),
    );
    button(
        ui,
        Icon::ArrowDown,
        down.is_some(),
        crate::tl!("Move down"),
        crate::tl!("Already at the bottom"),
        move_to(down),
    );
    button(
        ui,
        crate::i18n::mirror_icon(Icon::ArrowLeft),
        entry.level > 0,
        crate::tl!("Move out a level"),
        crate::tl!("Already at the first level"),
        indent(-1),
    );
    button(
        ui,
        crate::i18n::mirror_icon(Icon::ArrowRight),
        can_indent(menu, index),
        crate::tl!("Move in a level"),
        crate::tl!("The entry above must be at the same level or deeper"),
        indent(1),
    );
    if crate::widgets::icon_button_danger(ui, Icon::Trash, true, crate::tl!("Remove")).clicked() {
        runs.push(("menu.entry_remove", json!({ "id": entry.id })));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(levels: &[u8]) -> PlayerMenu {
        PlayerMenu {
            entries: levels
                .iter()
                .zip(1..)
                .map(|(level, n)| MenuEntry {
                    id: format!("e{n}"),
                    title: format!("Entry {n}"),
                    level: *level,
                    ..MenuEntry::default()
                })
                .collect(),
            ..PlayerMenu::default()
        }
    }

    #[test]
    fn an_entry_moves_past_its_neighbour_and_into_the_next_group() {
        // 1, 1.1, 1.2, 2, 2.1
        let menu = menu(&[0, 1, 1, 0, 1]);
        assert_eq!(moves(&menu, 0), (None, Some(2)));
        assert_eq!(moves(&menu, 1), (Some(0), Some(2)));
        assert_eq!(moves(&menu, 2), (Some(1), Some(3)));
        assert_eq!(moves(&menu, 3), (Some(0), None));
        assert_eq!(moves(&menu, 4), (Some(3), None));
    }

    #[test]
    fn an_entry_goes_in_only_under_one_at_its_level() {
        let menu = menu(&[0, 0, 1, MAX_MENU_LEVEL]);
        assert!(!can_indent(&menu, 0));
        assert!(
            !can_indent(&menu, 1),
            "what is under it is at the last level"
        );
        assert!(!can_indent(&menu, 2));
    }
}
