//! Sections of the Properties panel (`docs/ui/panels.md`): a header with a
//! collapse chevron, the section's common rows, and a **More…** link that adds
//! the full rows in place, under the common ones. Which sections are collapsed
//! and which have More… open is kept per section id in the preferences, so it
//! survives selection changes and restarts.

use egui::{Rect, Sense, Ui, vec2};
use serde::{Deserialize, Serialize};

use crate::Editor;
use crate::panels::{PanelsState, Section};

/// Which rows of a section a [`show_section`] draw call is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionRows {
    /// The rows always shown while the section is expanded.
    Common,
    /// The rows More… adds under the common ones.
    More,
}

/// Collapsed sections and open More… links, by [`Section::id`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionPrefs {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collapsed: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more_open: Vec<String>,
}

impl SectionPrefs {
    /// Whether `section` is collapsed to its header.
    #[must_use]
    pub fn is_collapsed(&self, section: Section) -> bool {
        self.collapsed.iter().any(|id| id == section.id())
    }

    /// Whether `section` shows its More… rows.
    #[must_use]
    pub fn is_more_open(&self, section: Section) -> bool {
        self.more_open.iter().any(|id| id == section.id())
    }

    /// Collapse or expand `section`.
    pub fn set_collapsed(&mut self, section: Section, collapsed: bool) {
        set_member(&mut self.collapsed, section.id(), collapsed);
    }

    /// Open or close `section`'s More… rows.
    pub fn set_more_open(&mut self, section: Section, open: bool) {
        set_member(&mut self.more_open, section.id(), open);
    }
}

fn set_member(list: &mut Vec<String>, id: &str, member: bool) {
    let present = list.iter().any(|x| x == id);
    if member && !present {
        list.push(id.to_owned());
    } else if !member && present {
        list.retain(|x| x != id);
    }
}

/// Header with collapse chevron, then `draw(Common)`; when `has_more`, a "More…"/"Less" link,
/// and `draw(More)` while open. Reads/writes `editor.ui.panels.sections`.
pub fn show_section(
    editor: &mut Editor,
    ui: &mut Ui,
    section: Section,
    has_more: bool,
    mut draw: impl FnMut(&mut Editor, &mut Ui, SectionRows),
) {
    if !begin_section(&mut editor.ui.panels, ui, section) {
        return;
    }
    draw(editor, ui, SectionRows::Common);
    if has_more && more_link(&mut editor.ui.panels, ui, section) {
        draw(editor, ui, SectionRows::More);
    }
}

/// The hairline between two sections: lighter spacing than the rows' separator, as the
/// header below it already marks the break.
fn section_separator(ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    ui.add_space(8.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        egui::Stroke::new(1.0, p.border),
    );
    ui.add_space(8.0);
}

/// Frames a launcher's section scroll is retried before giving up.
const FOCUS_TRIES: u8 = 8;

/// How long a header a launcher brought into view stays highlighted.
const FLASH_SECS: f64 = 0.8;

/// Draw `section`'s header (a separator above it unless it is the first of its
/// tab) and return whether the section is expanded. A click on the header
/// collapses or expands it. When a launcher asked for the section, the header
/// scrolls into view and flashes.
pub(crate) fn begin_section(state: &mut PanelsState, ui: &mut Ui, section: Section) -> bool {
    section_header(state, ui, section, None).0
}

/// [`begin_section`] with a ↘ launcher at the header's right edge, for a section whose
/// settings panel has not moved into Properties yet. Returns whether the section is
/// expanded and whether the launcher was clicked.
pub(crate) fn begin_section_with_launcher(
    state: &mut PanelsState,
    ui: &mut Ui,
    section: Section,
    launcher_tip: &str,
) -> (bool, bool) {
    section_header(state, ui, section, Some(launcher_tip))
}

fn section_header(
    state: &mut PanelsState,
    ui: &mut Ui,
    section: Section,
    launcher_tip: Option<&str>,
) -> (bool, bool) {
    if std::mem::take(&mut state.first_section) {
        ui.add_space(4.0);
    } else {
        section_separator(ui);
    }
    let collapsed = state.sections.is_collapsed(section);
    let p = coursecraft_render::palette(ui.ctx());
    let label = crate::tl!(section.label());
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    let now = ui.input(|i| i.time);
    if let Some((flashed, until)) = state.flash {
        if flashed == section && now < until {
            ui.painter()
                .rect_filled(rect.expand(2.0), 4.0, p.accent.gamma_multiply(0.25));
            ui.ctx().request_repaint();
        } else if flashed == section {
            state.flash = None;
        }
    }
    if response.hovered() {
        ui.painter().rect_filled(rect, 4.0, p.hover);
    }
    let icon = if collapsed {
        coursecraft_render::Icon::CaretRight
    } else {
        coursecraft_render::Icon::CaretDown
    };
    let icon_rect = Rect::from_min_size(rect.min, vec2(16.0, rect.height()));
    ui.painter().text(
        icon_rect.center(),
        egui::Align2::CENTER_CENTER,
        icon.codepoint().to_string(),
        egui::FontId::new(12.0, egui::FontFamily::Name("phosphor".into())),
        p.text_secondary,
    );
    let launcher_w = if launcher_tip.is_some() { 24.0 } else { 0.0 };
    let caption = coursecraft_render::caption(label);
    let galley = egui::WidgetText::from(caption).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        (rect.width() - 20.0 - launcher_w).max(10.0),
        egui::TextStyle::Body,
    );
    let text_pos = egui::pos2(
        icon_rect.max.x + 4.0,
        rect.center().y - galley.size().y / 2.0,
    );
    ui.painter().galley(text_pos, galley, p.text_secondary);
    let tip = if collapsed {
        crate::tl!("Expand section")
    } else {
        crate::tl!("Collapse section")
    };
    let response = response.on_hover_text(tip);
    // A disclosure, not a button: assistive tech reads it as a section that opens and
    // closes, and it stays apart from the ↘ launcher that carries the same name.
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::DisclosureTriangle, true, label));
    let mut launched = false;
    if let Some(tip) = launcher_tip {
        let launcher_rect = Rect::from_min_size(
            egui::pos2(rect.max.x - 24.0, rect.center().y - 12.0),
            vec2(24.0, 24.0),
        );
        launched = crate::ribbon::widgets::launcher(ui, launcher_rect, label, true)
            .on_hover_text(crate::tl!(tip))
            .clicked();
    }
    if response.clicked() && !launched {
        state.sections.set_collapsed(section, !collapsed);
    }
    focus_on(state, ui, section, rect, now);
    let expanded = !state.sections.is_collapsed(section);
    if expanded {
        ui.add_space(2.0);
    }
    (expanded, launched)
}

/// Scroll a launcher's section header into view, retrying while a just-opened
/// panel settles its size, then flash it.
fn focus_on(state: &mut PanelsState, ui: &mut Ui, section: Section, rect: Rect, now: f64) {
    // A section still owned by a settings panel scrolls there, not here.
    if state.focus != Some(section)
        || section.panel() != crate::dock::Panel::Properties
        || ui.is_sizing_pass()
    {
        return;
    }
    state.hint = None;
    state.focus_tries += 1;
    if ui.clip_rect().contains_rect(rect) && state.focus_tries > 1
        || state.focus_tries >= FOCUS_TRIES
    {
        state.focus = None;
        state.focus_tries = 0;
        state.flash = Some((section, now + FLASH_SECS));
    } else {
        ui.scroll_to_rect(rect, Some(egui::Align::TOP));
    }
    ui.ctx().request_repaint();
}

/// The "More…" / "Less" link under a section's common rows; returns whether
/// More… is open (after this frame's click).
pub(crate) fn more_link(state: &mut PanelsState, ui: &mut Ui, section: Section) -> bool {
    let open = state.sections.is_more_open(section);
    let text = if open {
        crate::tl!("Less")
    } else {
        crate::tl!("More…")
    };
    ui.add_space(4.0);
    if crate::quiet_button(ui, text, crate::QuietTone::Accent, true).clicked() {
        state.sections.set_more_open(section, !open);
    }
    state.sections.is_more_open(section)
}
