//! The ribbon: tab strip and the open tab's groups, drawn from [`spec`].
//!
//! M37 step 1 (docs/ui/implementation.md § 6): the ribbon is drawn beside the old
//! menu bar and toolbar, behind View › Ribbon. Every control comes from the spec;
//! one whose feature is missing is not drawn, one that cannot act now is drawn disabled
//! with its reason in the tooltip.

pub mod contextual;
pub mod effect_art;
pub mod gallery;
pub mod help;
pub mod motion_presets;
pub mod path_options;
pub mod spec;
pub mod strip;
pub mod style_menus;
pub mod table_grid;
pub mod text_icons;
pub mod text_link;
pub mod widgets;

#[cfg(test)]
mod contextual_tests;
#[cfg(test)]
mod gallery_tests;
#[cfg(test)]
mod m83c_button_tests;
#[cfg(test)]
mod m88_button_border_group_tests;
#[cfg(test)]
mod m88_effect_3d_tests;
#[cfg(test)]
mod m88_shape_effects_tests;
#[cfg(test)]
mod picture_style_tests;
#[cfg(test)]
mod polish_tests;
#[cfg(test)]
mod spec_tests;

use coursecraft_render::Icon;
use egui::{Align2, FontId, Rect, Response, Sense, Ui, pos2, vec2};
use serde_json::json;

use crate::properties::PropertiesTab;
use crate::{Editor, EditorRequest};
use coursecraft_render::ThemePref;
use spec::{Action, Group, Item, Kind, Menu, Tab, TabWhen, UiAction, UiMenu};
use widgets::{CAPTION_H, CONTROLS_H, SMALL_H};

/// Height of the tab strip.
pub const STRIP_H: f32 = 26.0;
/// Height of the whole ribbon when open.
pub const RIBBON_H: f32 = STRIP_H + CONTROLS_H + CAPTION_H + 8.0;

/// What the ribbon shows.
#[derive(Debug, Clone, PartialEq)]
pub struct RibbonState {
    /// Drawn instead of the flat toolbar (Preferences › Appearance › Ribbon).
    pub visible: bool,
    /// The open tab's id.
    pub tab: &'static str,
    /// Only the tab strip is shown.
    pub collapsed: bool,
    /// Each group's drawn width (group id, width), measured when it was last
    /// drawn whole; groups that don't fit shrink to one button, rightmost first.
    pub group_widths: Vec<(&'static str, f32)>,
    /// The `(lang, font_epoch)` that `group_widths` was measured for.
    pub(crate) group_widths_key: Option<(crate::i18n::Lang, u64)>,
    /// Where the ribbon was drawn last frame: a click there leaves the text
    /// being edited on the canvas open, so Bold acts on it.
    pub rect: Rect,
    /// What the text controls act on this frame (`crate::text_format`).
    pub text: Result<crate::text_format::TextState, &'static str>,
    /// True when every target in `text` is a button (used to disable unsupported text ops).
    pub text_all_buttons: bool,
    /// Master View was open last frame (it opens on the Slide Master tab).
    pub in_master: bool,
    /// Feedback Layouts was open last frame (it opens on its own tab).
    pub in_feedback_layouts: bool,
    /// The last open tab that is not contextual: it comes back when the open
    /// contextual tab goes away.
    pub last_main_tab: &'static str,
    /// The Hyperlink window, while it is open.
    pub link_dialog: Option<text_link::LinkDialog>,
    /// Text was being edited on the canvas last frame.
    pub was_editing: bool,
    /// The tab whose single click just opened it (or expanded the ribbon), and
    /// when: the second click of that double-click must not collapse it again.
    pub tab_opened: Option<(&'static str, f64)>,
    /// The colour Font Color applies when its main part is clicked (`#RRGGBB`), the last one
    /// picked from the ribbon. Unset: the theme accent.
    pub last_font_color: Option<String>,
    /// The colour Highlight applies when its main part is clicked. Unset: yellow.
    pub last_highlight: Option<String>,
    /// The colour Text Fill applies when its main part is clicked. Unset: the theme accent.
    pub last_fill: Option<String>,
    /// Last non-zero volume per `(slide_id, object_id)` for mute-toggle restore.
    pub last_media_volume: std::collections::HashMap<(String, String), f32>,
    /// Pinned ribbon item ids on the Quick Access Toolbar.
    pub quick_access: Vec<String>,
    /// What `text` was computed from; `None` forces a recompute.
    pub(crate) text_key: Option<TextStateKey>,
}

/// Every input of the cached text state while no inline edit is open.
///
/// While an inline edit is open the buffer, runs and caret change per keystroke,
/// so that case is never cached.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TextStateKey {
    course_epoch: u64,
    revision: u64,
    story_view: bool,
    editing_state: Option<crate::ui_state::StateEditSession>,
    selection: crate::selection::Selection,
    table_cells: TableCells,
    pending_caret_style: Option<crate::properties::PendingCaretStyle>,
}

/// The selected table cell and the other end of the selected range.
type TableCells = (Option<(usize, usize)>, Option<(usize, usize)>);

impl TextStateKey {
    fn of(editor: &Editor) -> Self {
        Self {
            course_epoch: editor.course_epoch,
            revision: editor.session.revision,
            story_view: editor.ui.story_view,
            editing_state: editor.ui.editing_state.clone(),
            selection: editor.selection.clone(),
            table_cells: (editor.ui.table_cell, editor.ui.table_cell_focus),
            pending_caret_style: editor.ui.properties.pending_caret_style.clone(),
        }
    }

    /// Same as `*self == Self::of(editor)` without cloning.
    fn matches(&self, editor: &Editor) -> bool {
        self.course_epoch == editor.course_epoch
            && self.revision == editor.session.revision
            && self.story_view == editor.ui.story_view
            && self.editing_state == editor.ui.editing_state
            && self.selection == editor.selection
            && self.table_cells == (editor.ui.table_cell, editor.ui.table_cell_focus)
            && self.pending_caret_style == editor.ui.properties.pending_caret_style
    }
}

/// Longest gap between the two clicks of a double-click on a tab.
const DOUBLE_CLICK_SECS: f64 = 0.6;

impl Default for RibbonState {
    fn default() -> Self {
        Self {
            visible: true,
            tab: "home",
            collapsed: false,
            group_widths: Vec::new(),
            group_widths_key: None,
            rect: Rect::NOTHING,
            text: Err(""),
            text_all_buttons: false,
            last_main_tab: "home",
            was_editing: false,
            link_dialog: None,
            tab_opened: None,
            in_master: false,
            in_feedback_layouts: false,
            last_font_color: None,
            last_highlight: None,
            last_fill: None,
            last_media_volume: std::collections::HashMap::new(),
            quick_access: Vec::new(),
            text_key: None,
        }
    }
}

/// Height the ribbon panel needs now.
#[must_use]
pub fn height(state: &RibbonState) -> f32 {
    if state.collapsed {
        STRIP_H + 4.0
    } else {
        RIBBON_H
    }
}

/// Measure ribbon heights for the current interface language and active font.
///
/// English keeps the baseline constants (`STRIP_H`, `CONTROLS_H`, `CAPTION_H`,
/// `SMALL_H`) unchanged; scripts with taller line boxes grow by the exact extra
/// height their laid-out text requires, with no hard-coded list of languages.
#[must_use]
pub fn measure_metrics(ctx: &egui::Context, editor: &Editor) -> widgets::RibbonMetrics {
    let tab_id = if spec::tab(editor.ui.ribbon.tab).is_some() {
        editor.ui.ribbon.tab
    } else {
        "home"
    };
    let lang = crate::i18n::current();
    let font_epoch = coursecraft_render::font_epoch(ctx);
    let line_extra_bits = coursecraft_render::ui_line_height_extra(ctx).to_bits();
    let cache_key = (
        tab_id,
        lang,
        font_epoch,
        line_extra_bits,
        editor.ui.story_view,
        editor.ui.master_view,
        editor.ui.feedback_layouts_view,
        editor.selection.object.is_some(),
    );
    let cache_id = egui::Id::unique("ribbon_metrics_cache");
    if let Some((saved_key, saved)) = ctx.data(|d| {
        d.get_temp::<(
            (
                &'static str,
                crate::i18n::Lang,
                u64,
                u32,
                bool,
                bool,
                bool,
                bool,
            ),
            widgets::RibbonMetrics,
        )>(cache_id)
    }) && saved_key == cache_key
    {
        return saved;
    }

    let col = egui::Color32::PLACEHOLDER;
    let strip_font = FontId::proportional(13.0);
    let caption_font = FontId::proportional(11.0);
    let large_font = FontId::proportional(11.5);
    let small_font = FontId::proportional(12.0);

    let (strip_extra, caption_extra, small_extra, max_small_ink_h, base_large_2h, large_labels) =
        ctx.fonts_mut(|f| {
            let base_strip_h = coursecraft_render::base_row_height(strip_font.size);
            let mut max_strip_h = base_strip_h;
            let mut max_strip_need = STRIP_H;
            let mut measure_strip = |label: &str| {
                let g = f.layout_no_wrap(label.to_owned(), strip_font.clone(), col);
                max_strip_h = max_strip_h.max(g.size().y);
                let mb = g.mesh_bounds;
                if mb.is_positive() && mb.is_finite() {
                    let cy = g.rect.center().y;
                    let half = (cy - mb.min.y).max(mb.max.y - cy).max(0.0);
                    // File pill is r.shrink(2.0) inside (strip_h - 2.0), so +8 keeps text clear.
                    max_strip_need = max_strip_need.max((half * 2.0 + 8.0).ceil());
                }
            };
            for label in [tl!("File"), tl!("Search")] {
                measure_strip(label);
            }
            for tab in main_tabs(editor) {
                measure_strip(tab_label(tab));
            }
            for ct in contextual::visible_tabs(editor) {
                measure_strip(tl!(ct.tab.label));
            }
            let strip_extra = (max_strip_h - base_strip_h)
                .max(max_strip_need - STRIP_H)
                .max(0.0)
                .ceil();

            let base_caption_h = coursecraft_render::base_row_height(caption_font.size);
            let base_large_2h = coursecraft_render::base_row_height(large_font.size) * 2.0;
            let base_small_h = coursecraft_render::base_row_height(small_font.size);

            let mut max_caption_h = base_caption_h;
            let mut max_caption_need = CAPTION_H;
            let mut max_small_h = base_small_h;
            let mut max_small_ink_h = 0.0_f32;
            let mut large_labels: Vec<Vec<&'static str>> = Vec::new();

            if let Some(tab) = spec::tab(tab_id) {
                let groups = match tab.map_groups {
                    Some(mg) if editor.ui.story_view => mg,
                    _ => tab.groups,
                };
                for group in groups {
                    if !group.has_visible_items() {
                        continue;
                    }
                    let cap = tl!(group.label);
                    let cap_g = f.layout_no_wrap(cap.to_owned(), caption_font.clone(), col);
                    max_caption_h = max_caption_h.max(cap_g.size().y);
                    let mb = cap_g.mesh_bounds;
                    if mb.is_positive() && mb.is_finite() {
                        let cy = cap_g.rect.center().y;
                        let half = (cy - mb.min.y).max(mb.max.y - cy).max(0.0);
                        max_caption_need = max_caption_need.max((half * 2.0 + 4.0).ceil());
                    }
                    // A shrunk group renders its caption as a large split button.
                    large_labels.push(widgets::wrap_label(cap));
                    for item in group.items {
                        if item.is_hidden() || !shown_for_selection(editor, item.action) {
                            continue;
                        }
                        let label = tl!(item.label);
                        match item.kind {
                            Kind::Large | Kind::LargeSplit => {
                                large_labels.push(widgets::wrap_label(label));
                            }
                            Kind::Small | Kind::SmallSplit => {
                                let g = f.layout_no_wrap(label.to_owned(), small_font.clone(), col);
                                max_small_h = max_small_h.max(g.size().y);
                                if g.mesh_bounds.is_positive() && g.mesh_bounds.is_finite() {
                                    max_small_ink_h = max_small_ink_h.max(g.mesh_bounds.height());
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }

            let caption_extra = (max_caption_h - base_caption_h)
                .max(max_caption_need - CAPTION_H)
                .max(0.0)
                .ceil();
            let small_extra = (max_small_h - base_small_h).max(0.0).ceil();
            (
                strip_extra,
                caption_extra,
                small_extra,
                max_small_ink_h,
                base_large_2h,
                large_labels,
            )
        });
    let mut max_large_h = base_large_2h;
    for lines in &large_labels {
        let h = widgets::large_label_galley(ctx, lines, 11.5, col, egui::Align::Center)
            .size()
            .y;
        max_large_h = max_large_h.max(h);
    }
    let raw_large_extra = (max_large_h - base_large_2h).max(0.0).ceil();
    let large_extra = if raw_large_extra > 0.0 {
        raw_large_extra + 4.0
    } else {
        0.0
    };
    let small_h = (SMALL_H + small_extra).max((max_small_ink_h + 4.0).ceil());
    let controls_h = (CONTROLS_H + large_extra).max(small_h * 3.0);
    let metrics = widgets::RibbonMetrics {
        strip_h: STRIP_H + strip_extra,
        controls_h,
        caption_h: CAPTION_H + caption_extra,
        small_h,
    };

    ctx.data_mut(|d| d.insert_temp(cache_id, (cache_key, metrics)));
    metrics
}

/// Height the ribbon panel needs now for the active language and font.
#[must_use]
pub fn height_for(ctx: &egui::Context, editor: &Editor) -> f32 {
    let m = measure_metrics(ctx, editor);
    if editor.ui.ribbon.collapsed {
        m.strip_h + 4.0
    } else {
        m.strip_h + m.controls_h + m.caption_h + 8.0
    }
}

/// The tooltip of a disabled control.
#[must_use]
pub fn disabled_reason(action: Action) -> Option<String> {
    match action {
        Action::NotYet(reason) => Some(craft_i18n::fmt(
            tl!("Not available yet: {reason}"),
            &[("reason", tl!(reason))],
        )),
        Action::NotPlanned(reason) => Some(craft_i18n::fmt(
            tl!("Not planned: {reason}"),
            &[("reason", tl!(reason))],
        )),
        Action::Command(_) | Action::Ui(_) | Action::Text(_) => None,
    }
}

/// Whether `action` can run now, with the reason when it cannot.
pub(crate) fn action_availability(
    editor: &Editor,
    action: Action,
    blocked: Option<&'static str>,
) -> Result<(), String> {
    availability(editor, action, blocked)
}

/// Recompute the cached text-format target state used by `Action::Text(_)` availability.
///
/// Skipped when none of its inputs changed since the last call. An open inline
/// edit is never cached.
pub(crate) fn refresh_text_state(editor: &mut Editor) {
    if editor.ui.inline_edit.is_some() {
        editor.ui.ribbon.text_key = None;
    } else if editor
        .ui
        .ribbon
        .text_key
        .as_ref()
        .is_some_and(|key| key.matches(editor))
    {
        return;
    } else {
        editor.ui.ribbon.text_key = Some(TextStateKey::of(editor));
    }
    let found = crate::text_format::targets(editor);
    editor.ui.ribbon.text_all_buttons = matches!(
        &found,
        Ok(targets)
            if !targets.is_empty()
                && targets
                    .iter()
                    .all(|t| crate::text_format::is_button_target(editor, t))
    );
    editor.ui.ribbon.text = found.and_then(|_| {
        crate::text_format::state(editor)
            .ok_or("Select a text box, button, or shape that holds text")
    });
}

/// Dispatch an enabled ribbon/command action from the ribbon or Command Search.
pub(crate) fn dispatch_action(
    editor: &mut Editor,
    action: Action,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    run_with(editor, action, ctx, None, requests);
}

/// Whether `action` can run now, with the reason when it cannot.
pub fn availability(
    editor: &Editor,
    action: Action,
    blocked: Option<&'static str>,
) -> Result<(), String> {
    if let Some(reason) = disabled_reason(action) {
        return Err(reason);
    }
    if let Some(reason) = blocked {
        return Err(tl!(reason).to_owned());
    }
    match action {
        Action::Command(id) => {
            if crate::menu::adapter(editor, id).is_some() {
                Ok(())
            } else {
                Err(tl!(crate::menu::adapter_reason(editor, id)).to_owned())
            }
        }
        Action::Ui(ui_action) => ui_available(editor, ui_action).map_err(|r| tl!(r).to_owned()),
        Action::Text(op) => match &editor.ui.ribbon.text {
            Ok(_) => {
                if editor.ui.ribbon.text_all_buttons
                    && crate::text_format::op_unsupported_on_button(op)
                {
                    Err(tl!("Not available on buttons").to_owned())
                } else if crate::text_format::editing_custom_state(editor)
                    && crate::text_format::op_unsupported_in_state(op)
                {
                    Err(tl!(STATE).to_owned())
                } else {
                    Ok(())
                }
            }
            Err(reason) => Err(tl!(reason).to_owned()),
        },
        Action::NotYet(_) | Action::NotPlanned(_) => Ok(()),
    }
}

/// Select All needs the slide editor.
fn select_all_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.ui.story_view {
        Err("Open a slide first")
    } else {
        Ok(())
    }
}

pub(crate) const MASTER: &str = "Not available in Master View";

pub(crate) const STATE: &str = "Not available inside a state";

/// The user documentation, on the project's site.
const GUIDE_URL: &str = "https://github.com/ad1-kamath/coursecraft/tree/main/docs";

/// Whether the Format or Animation Painter can be clicked now.
fn painter_available(
    editor: &Editor,
    kind: crate::format_painter::PainterKind,
) -> Result<(), &'static str> {
    let armed = editor
        .ui
        .format_painter
        .as_ref()
        .is_some_and(|p| p.kind == kind);
    let can_arm = match kind {
        crate::format_painter::PainterKind::Animation => editor.can_arm_animation_painter(),
        crate::format_painter::PainterKind::Format => editor.can_arm_format_painter(),
    };
    if editor.is_editing_custom_state() {
        Err(crate::STATE_LOCK_TOOLTIP)
    } else if editor.ui.master_view && kind == crate::format_painter::PainterKind::Format {
        Err(MASTER)
    } else if armed || can_arm {
        Ok(())
    } else if kind == crate::format_painter::PainterKind::Animation {
        Err("Select one object or group to copy its animations")
    } else {
        Err("Select an object to copy its format")
    }
}

fn focus_order_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.ui.master_view {
        Err(MASTER)
    } else if editor.is_editing_custom_state() {
        Err(STATE)
    } else if editor
        .session
        .course
        .slide(&editor.selection.slide)
        .is_some()
    {
        Ok(())
    } else {
        Err("Select a slide first")
    }
}

/// A slide dialog needs a slide, in neither a master nor a state.
fn slide_dialog_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.ui.master_view {
        Err(MASTER)
    } else if editor.is_editing_custom_state() {
        Err(STATE)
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

/// Reset Slide needs a play slide with a master that exists, outside Master
/// View and state editing.
fn reset_slide_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.ui.master_view {
        Err(MASTER)
    } else if editor.is_editing_custom_state() {
        Err(STATE)
    } else if let Some(slide) = editor.session.course.play_slide(&editor.selection.slide) {
        match slide.master.as_deref() {
            Some(master) if editor.session.course.master(master).is_some() => Ok(()),
            Some(_) => Err("This slide's master does not exist"),
            None => Err("This slide has no master"),
        }
    } else {
        Err("Select a slide first")
    }
}

/// Hide Background Graphics needs a play slide with a master that exists,
/// outside Master View and state editing.
fn hide_master_graphics_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.ui.master_view {
        // In Master View the flag belongs to a layout: it hides the layout's master graphics.
        if editor.session.course.is_layout(&editor.selection.slide) {
            Ok(())
        } else if editor
            .session
            .course
            .master(&editor.selection.slide)
            .is_some()
        {
            Err("Select a layout: a master has no master graphics to hide")
        } else {
            Err("Select a slide master first")
        }
    } else if editor.is_editing_custom_state() {
        Err(STATE)
    } else if let Some(slide) = editor.session.course.play_slide(&editor.selection.slide) {
        match slide.master.as_deref() {
            Some(master) if editor.session.course.master(master).is_some() => Ok(()),
            Some(_) => Err("This slide's master does not exist"),
            None => Err("This slide has no master"),
        }
    } else {
        Err("Select a slide first")
    }
}

/// Duplicate Layout needs a layout selected in Master View.
fn layout_edit_available(editor: &Editor) -> Result<(), &'static str> {
    master_edit_available(editor)?;
    if editor.session.course.is_layout(&editor.selection.slide) {
        Ok(())
    } else {
        Err("Select a layout first")
    }
}

/// Apply Layout needs a slide of the course and a master to apply.
fn apply_layout_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.ui.master_view {
        Err(MASTER)
    } else if editor.is_editing_custom_state() {
        Err(STATE)
    } else if editor.session.course.masters.is_empty() {
        Err("This course has no masters")
    } else if editor
        .session
        .course
        .play_slide(&editor.selection.slide)
        .is_some()
    {
        Ok(())
    } else {
        Err("Select a slide first")
    }
}

/// Preserve, Title and Insert Placeholder act on the master being edited.
fn master_edit_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.ui.master_view
        && editor
            .session
            .course
            .master(&editor.selection.slide)
            .is_some()
    {
        Ok(())
    } else {
        Err("Select a slide master first")
    }
}

/// Mouse needs a play slide outside Master View and state editing.
fn mouse_cursor_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.ui.master_view {
        Err(MASTER)
    } else if editor.is_editing_custom_state() {
        Err(STATE)
    } else if editor
        .session
        .course
        .play_slide(&editor.selection.slide)
        .is_some()
    {
        Ok(())
    } else {
        Err("Select a slide first")
    }
}

/// Convert to Custom Question needs a normal slide without a question, outside Master View
/// and state editing.
fn convert_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.ui.master_view {
        Err(MASTER)
    } else if editor.is_editing_custom_state() {
        Err(STATE)
    } else {
        crate::convert_question::available(editor)
    }
}

/// Start Section needs a selected scene slide outside Master View.
fn start_section_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.ui.master_view {
        Err(MASTER)
    } else if crate::slides::scene_of_slide(&editor.session.course, &editor.selection.slide)
        .is_some()
    {
        Ok(())
    } else {
        Err("Select a slide first")
    }
}

/// Help › Copy System Info needs the desktop host, which reads the graphics adapter.
pub(crate) fn system_info_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.automation_available && !cfg!(target_arch = "wasm32") {
        Ok(())
    } else {
        Err("Copy System Info is desktop-only")
    }
}

/// Insert › Video › Record Webcam… availability.
fn record_webcam_available(editor: &Editor) -> Result<(), &'static str> {
    if cfg!(target_arch = "wasm32") || !editor.file_ops_available {
        Err("Webcam recording needs the desktop app")
    } else if editor.ui.story_view {
        Err("Open a slide first")
    } else if editor.ui.master_view {
        Err("Not available in slide masters")
    } else if editor.is_editing_custom_state() {
        Err(STATE)
    } else {
        Ok(())
    }
}

/// AI › Write › Insert Text needs a slide open in normal slide view.
fn ai_insert_text_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.ui.story_view {
        Err("Open a slide first")
    } else if editor.ui.master_view {
        Err(MASTER)
    } else if editor.is_editing_custom_state() {
        Err(STATE)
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

/// AI › Write › Summary needs at least one slide in the course.
fn ai_summary_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.session.course.slides().next().is_none() {
        Err("Add a slide first")
    } else {
        Ok(())
    }
}

/// AI › Assess › Question needs a scene slide open in normal slide view.
fn ai_question_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.ui.story_view {
        Err("Open a slide first")
    } else if editor.ui.master_view {
        Err(MASTER)
    } else if editor.is_editing_custom_state() {
        Err(STATE)
    } else if !editor
        .session
        .course
        .slides()
        .any(|s| s.id == editor.selection.slide)
    {
        Err("Select a slide first")
    } else {
        Ok(())
    }
}

/// Reset works for the chosen layout even when it was deleted (that is how
/// it comes back).
fn feedback_layout_reset_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.current_feedback_kind().is_some() {
        Ok(())
    } else {
        Err("Pick a feedback layout first")
    }
}

/// Apply needs the layout to exist; a deleted one must be reset first.
fn feedback_layout_apply_available(editor: &Editor) -> Result<(), &'static str> {
    match editor.current_feedback_kind() {
        Some(kind) if editor.session.course.feedback_layout(kind).is_some() => Ok(()),
        Some(_) => Err("Reset this layout first"),
        None => Err("Pick a feedback layout first"),
    }
}

/// Whether the slide on the canvas can be previewed.
fn preview_available(editor: &Editor) -> Result<(), &'static str> {
    let slide = &editor.selection.slide;
    if editor.ui.master_view {
        Err(MASTER)
    } else if slide.is_empty() {
        Err("Select a slide first")
    } else if editor.session.course.bank_slide(slide).is_some() {
        Err("Question bank slides can't be previewed directly")
    } else {
        Ok(())
    }
}

/// AI › Captions and Timing: transcripts, and what is made from them.
fn speech_available(editor: &Editor, action: UiAction) -> Result<(), &'static str> {
    if action == UiAction::SpeechModels {
        return if editor.transcription_available {
            Ok(())
        } else {
            Err("Transcription needs the desktop app")
        };
    }
    ai_question_available(editor)?;
    editor.audio_window_free()?;
    match action {
        UiAction::Transcribe => crate::transcription::ribbon_clip(editor).map(|_| ()),
        UiAction::CaptionsFromTranscript => {
            crate::transcription::ribbon_transcribed_clip(editor).map(|_| ())
        }
        _ => crate::transcription::ribbon_any_transcript(editor),
    }
}

pub(crate) fn ui_available(editor: &Editor, action: UiAction) -> Result<(), &'static str> {
    let master = editor.ui.master_view;
    let state = editor.is_editing_custom_state();
    match action {
        UiAction::Paste
        | UiAction::PasteKeepSource
        | UiAction::PasteTextOnly
        | UiAction::PasteSpecial => crate::menu::clipboard_rules(editor).paste,
        UiAction::FocusOrder => focus_order_available(editor),
        UiAction::SelectAll => select_all_available(editor),
        UiAction::Cut => crate::menu::clipboard_rules(editor).cut,
        UiAction::Copy => crate::menu::clipboard_rules(editor).copy,
        UiAction::AnimationPainter => {
            painter_available(editor, crate::format_painter::PainterKind::Animation)
        }
        UiAction::Stagger => crate::timeline_stagger::available(editor),
        UiAction::FormatPainter => {
            painter_available(editor, crate::format_painter::PainterKind::Format)
        }
        UiAction::NewSlide | UiAction::NewScene => {
            if master {
                Err(MASTER)
            } else {
                Ok(())
            }
        }
        // The slide on the canvas; the ▾ menu has the course and the scene.
        UiAction::Preview => preview_available(editor),
        UiAction::DuplicateSlide => {
            if master {
                Err(MASTER)
            } else if editor
                .session
                .course
                .slide(&editor.selection.slide)
                .is_some()
            {
                Ok(())
            } else {
                Err("Select a slide first")
            }
        }
        UiAction::ResetSlideToMaster => reset_slide_available(editor),
        UiAction::MouseCursor => mouse_cursor_available(editor),
        UiAction::ConvertToQuestion => convert_available(editor),
        UiAction::HideMasterGraphics => hide_master_graphics_available(editor),
        UiAction::StartSection => start_section_available(editor),
        UiAction::Arrange => {
            if state {
                // Order and alignment are shared across all states (`N95`).
                Err(STATE)
            } else if editor.selection.object.is_some() {
                Ok(())
            } else {
                Err("Select an object first")
            }
        }
        UiAction::Publish => {
            if editor.file_ops_available {
                Ok(())
            } else {
                Err(crate::menu::FILE_OPS_DISABLED_MSG)
            }
        }
        UiAction::NarrationFromText | UiAction::NarrationAgain | UiAction::RecordNarration => {
            if master {
                Err(MASTER)
            } else if state {
                Err(STATE)
            } else {
                editor.audio_window_free()
            }
        }
        UiAction::AiInsertText => ai_insert_text_available(editor),
        UiAction::AiEditText => crate::text_format::targets(editor)
            .map(|_| ())
            .map_err(|_| "Select a text box or shape with text first"),
        UiAction::AiSummary => ai_summary_available(editor),
        UiAction::AiQuiz => Ok(()),
        UiAction::AiQuestion => ai_question_available(editor),
        UiAction::Transcribe
        | UiAction::CaptionsFromTranscript
        | UiAction::SyncToNarration
        | UiAction::SpeechModels => speech_available(editor, action),
        UiAction::RecordWebcam => record_webcam_available(editor),
        UiAction::Screenshot => editor.screenshot_support.available(),
        UiAction::FindReplace
        | UiAction::AllTriggers
        | UiAction::AltText
        | UiAction::Spelling
        | UiAction::FormatInspector
        | UiAction::Player => Ok(()),
        UiAction::SlideLayer | UiAction::Trigger | UiAction::Question | UiAction::Interaction => {
            slide_dialog_available(editor)
        }
        UiAction::InsertSlideNumber
        | UiAction::InsertSlideNumberOfTotal
        | UiAction::InsertSymbol
        | UiAction::InsertReference => {
            // The pickers open anywhere; the text goes in when the author chooses it.
            if matches!(action, UiAction::InsertSymbol | UiAction::InsertReference) {
                Ok(())
            } else {
                crate::insert_text::available(editor)
            }
        }
        UiAction::Table
        | UiAction::Chart
        | UiAction::ChartKind(_)
        | UiAction::Button
        | UiAction::HotspotRect
        | UiAction::HotspotOval
        | UiAction::HotspotFreeform
        | UiAction::Audio
        | UiAction::Video
        | UiAction::Lottie
        | UiAction::Icon
        | UiAction::WebObject
        | UiAction::InputText
        | UiAction::InputCheckbox
        | UiAction::InputRadio
        | UiAction::Slider
        | UiAction::Dial
        | UiAction::Marker
        | UiAction::Spotlight
        | UiAction::ScrollPanel => {
            if state {
                Err(STATE)
            } else if master && !matches!(action, UiAction::Button) {
                Err(MASTER)
            } else {
                Ok(())
            }
        }
        UiAction::Components => crate::components_ui::available(editor),
        UiAction::ResultsSlide | UiAction::Certificate | UiAction::CourseMap => {
            if master {
                Err(MASTER)
            } else {
                Ok(())
            }
        }
        UiAction::Picture
        | UiAction::Shape
        | UiAction::Caption
        | UiAction::TextBox
        | UiAction::MediaLibrary
        | UiAction::SlideView
        | UiAction::SlideMaster
        | UiAction::Translations
        | UiAction::ZoomFit
        | UiAction::ZoomIn
        | UiAction::ZoomOut
        | UiAction::Zoom100
        | UiAction::Rulers
        | UiAction::Grid
        | UiAction::Guides
        | UiAction::SnapToGrid
        | UiAction::SnapToGuides
        | UiAction::FlowArrows
        | UiAction::ShowOffSlideObjects
        | UiAction::ShowComments
        | UiAction::ThemeLight
        | UiAction::ThemeDark
        | UiAction::ThemeSystem
        | UiAction::ImportPptx
        | UiAction::ImportScorm
        | UiAction::ImportDocument
        | UiAction::ImportOutline => Ok(()),
        UiAction::ImportQuestions => {
            if editor.file_ops_available && !cfg!(target_arch = "wasm32") {
                Ok(())
            } else {
                Err(crate::menu::FILE_OPS_DISABLED_MSG)
            }
        }
        UiAction::AddMotionPath => {
            if master {
                Err(MASTER)
            } else if state {
                Err(STATE)
            } else if editor.selection.object.is_none() {
                Err("Select an object first")
            } else {
                Ok(())
            }
        }
        UiAction::Automation => {
            if editor.automation_available {
                Ok(())
            } else {
                Err("Automation is desktop-only")
            }
        }
        UiAction::SlideSize
        | UiAction::Themes
        | UiAction::CourseInfo
        | UiAction::CourseAudio
        | UiAction::About
        | UiAction::ThemeFonts
        | UiAction::SlideInspector
        | UiAction::AnimateInspector
        | UiAction::Guide
        | UiAction::Shortcuts
        | UiAction::Tutorials
        | UiAction::Welcome
        | UiAction::GitHub
        | UiAction::ReportProblem
        | UiAction::SuggestFeature
        | UiAction::CheckUpdates
        | UiAction::AiSettings => Ok(()),
        UiAction::CopySystemInfo => system_info_available(editor),
        UiAction::PlayClip => editor.clip_play_available(),
        UiAction::ConnectAgent => {
            if editor.automation_available {
                Ok(())
            } else {
                Err("AI agent connection is desktop-only")
            }
        }
        // Shape Effect and Button Effects write the base object, never a state.
        UiAction::EffectOptions if state => Err(STATE),
        UiAction::PanelAt(..) => Ok(()),
        UiAction::EffectOptions => crate::shape_effects::available(editor),
        UiAction::Context(op) => contextual::available(editor, op),
        UiAction::Gallery(g) => gallery::available(editor, g),
        UiAction::InsertMaster => Ok(()),
        UiAction::FeedbackLayouts | UiAction::CloseFeedbackLayouts => Ok(()),
        UiAction::ResetFeedbackLayout => feedback_layout_reset_available(editor),
        UiAction::ApplyFeedbackLayout => feedback_layout_apply_available(editor),
        UiAction::PreserveMaster | UiAction::MasterTitle | UiAction::InsertPlaceholder(_) => {
            master_edit_available(editor)
        }
        UiAction::DeleteMaster | UiAction::RenameMaster | UiAction::InsertLayout => {
            master_edit_available(editor)
        }
        UiAction::DuplicateLayout => layout_edit_available(editor),
        UiAction::ApplyLayout => apply_layout_available(editor),
        UiAction::SlideDesigns => crate::design_gallery::available(editor),
        UiAction::Effect(op) => gallery::effect_available(editor, op),
        UiAction::Hyperlink => text_link::available(editor),
        UiAction::Open(menu) => style_menus::available(editor, menu),
        // The Comments and Phone view panels also float when docking is off, like a Tools panel.
        UiAction::Panel(crate::dock::Panel::Comments | crate::dock::Panel::Phone) => Ok(()),
        UiAction::Panel(panel) if crate::panels::family(panel).floats_undocked() => Ok(()),
        UiAction::MorePanels => Ok(()),
        UiAction::Panel(_) | UiAction::ResetPanels => {
            if editor.ui.dock.enabled {
                Ok(())
            } else {
                Err("Turn on Docked Panels first")
            }
        }
    }
}

/// Run an enabled control's engine command.
pub(crate) fn run_command(editor: &mut Editor, id: &'static str) {
    if id == "object.duplicate" && editor.selection.is_multi() {
        // Every selected object, as Ctrl+D does (`N97`).
        editor.duplicate_selection();
    } else if id == "object.delete" {
        // A selected part of a clip owns Delete first (M109 s7).
        if crate::timeline::cuts::remove_selected_part(editor) {
            return;
        }
        // Always through `delete_selection`, single selection included: it
        // refuses locked objects (and handles state extras and path points)
        // where a bare `object.delete` would delete a locked object (BH-B4).
        editor.delete_selection();
    } else if let Some(params) = crate::menu::adapter(editor, id) {
        editor.run(id, params);
    }
}

/// Run an enabled control's action.
fn run(editor: &mut Editor, action: Action, resp: &Response, requests: &mut Vec<EditorRequest>) {
    run_with(editor, action, &resp.ctx, Some(resp), requests);
}

fn run_with(
    editor: &mut Editor,
    action: Action,
    ctx: &egui::Context,
    resp: Option<&Response>,
    requests: &mut Vec<EditorRequest>,
) {
    match action {
        Action::Command(id) => run_command(editor, id),
        Action::Ui(ui_action) => run_ui(editor, ui_action, ctx, resp, requests),
        Action::Text(op) => {
            if let Some(change) = text_change(editor, op) {
                apply_text_change(editor, &change);
            }
        }
        Action::NotYet(_) | Action::NotPlanned(_) => {}
    }
}

fn run_ui(
    editor: &mut Editor,
    action: UiAction,
    ctx: &egui::Context,
    resp: Option<&Response>,
    requests: &mut Vec<EditorRequest>,
) {
    match action {
        UiAction::Paste => crate::menu::paste_now(editor, ctx),
        UiAction::PasteKeepSource => {
            crate::clipboard::paste_now_with(editor, ctx, crate::clipboard::PasteMode::KeepSource)
        }
        UiAction::PasteTextOnly => {
            crate::clipboard::paste_now_with(editor, ctx, crate::clipboard::PasteMode::TextOnly)
        }
        UiAction::PasteSpecial => editor.open_paste_special(),
        UiAction::FocusOrder => editor.open_focus_order(),
        UiAction::Cut => crate::clipboard::cut(editor),
        UiAction::Copy => crate::clipboard::copy(editor),
        UiAction::FormatPainter => {
            if let Some(resp) = resp {
                crate::toolbar::format_painter_clicked(editor, resp);
            } else if editor
                .ui
                .format_painter
                .as_ref()
                .is_some_and(|p| p.kind == crate::format_painter::PainterKind::Format)
            {
                editor.ui.format_painter = None;
            } else {
                editor.arm_format_painter(false);
            }
        }
        UiAction::Stagger => crate::timeline_stagger::open_stagger_dialog(editor),
        UiAction::AnimationPainter => {
            if let Some(resp) = resp {
                crate::toolbar::painter_clicked(
                    editor,
                    resp,
                    crate::format_painter::PainterKind::Animation,
                );
            } else if editor
                .ui
                .format_painter
                .as_ref()
                .is_some_and(|p| p.kind == crate::format_painter::PainterKind::Animation)
            {
                editor.ui.format_painter = None;
            } else {
                editor.arm_animation_painter(false);
            }
        }
        UiAction::NewSlide => crate::toolbar::add_new_slide(editor),
        UiAction::NewScene => crate::toolbar::add_new_scene(editor),
        UiAction::DuplicateSlide => {
            let slide = editor.selection.slide.clone();
            editor.run("slide.duplicate", json!({ "slide": slide }));
        }
        UiAction::ResetSlideToMaster => {
            let slide = editor.selection.slide.clone();
            editor.run("slide.reset_to_master", json!({ "slide": slide }));
        }
        UiAction::HideMasterGraphics if editor.ui.master_view => {
            let id = editor.selection.slide.clone();
            let hide = editor
                .session
                .course
                .master(&id)
                .is_some_and(|layout| !layout.hide_master_graphics);
            editor.run(
                "master.update",
                json!({ "master": id, "hide_master_graphics": hide }),
            );
        }
        UiAction::HideMasterGraphics => {
            let slide_id = editor.selection.slide.clone();
            let hide = editor
                .session
                .course
                .play_slide(&slide_id)
                .is_some_and(|slide| !slide.hide_master_graphics);
            editor.run(
                "slide.update",
                json!({ "slide": slide_id, "hide_master_graphics": hide }),
            );
        }
        UiAction::MouseCursor => crate::cursor_dialog::open_cursor_dialog(editor),
        UiAction::ConvertToQuestion => crate::convert_question::open_dialog(editor),
        UiAction::StartSection => {
            let slide = editor.selection.slide.clone();
            crate::slides::set_scene_start_slide(editor, &slide);
        }
        UiAction::NarrationFromText => editor.open_speech_dialog(),
        UiAction::NarrationAgain => editor.open_all_narration_again(),
        UiAction::FindReplace => crate::find::open(editor),
        UiAction::AllTriggers => crate::all_triggers::open(editor),
        UiAction::SelectAll => editor.select_all_objects(),
        UiAction::AltText => editor.open_alt_text_dialog(),
        UiAction::AiInsertText => crate::ai_write::open_insert_text(editor),
        UiAction::AiEditText => crate::ai_write::open_edit_text(editor),
        UiAction::AiSummary => crate::ai_write::open_summary(editor),
        UiAction::AiQuiz => crate::ai_assess::open_quiz(editor),
        UiAction::AiQuestion => crate::ai_assess::open_question(editor),
        UiAction::Transcribe => {
            if let Ok((object, src)) = crate::transcription::ribbon_clip(editor) {
                let slide = editor.selection.slide.clone();
                crate::transcription::open_transcribe_dialog(editor, &slide, &object, &src);
            }
        }
        UiAction::CaptionsFromTranscript => {
            if let Ok((object, _)) = crate::transcription::ribbon_transcribed_clip(editor) {
                let slide = editor.selection.slide.clone();
                editor.open_captions_editor_from_transcript(&slide, &object);
            }
        }
        UiAction::SyncToNarration => {
            let clip = editor.selection.object.clone();
            editor.open_sync_to_narration(clip.as_deref());
        }
        UiAction::SpeechModels => editor.open_transcription_preferences(),
        UiAction::Spelling => crate::spell_check::open(editor),
        UiAction::FormatInspector => {
            crate::dock::request_properties_tab(editor, PropertiesTab::Object)
        }
        // Its menu opens on click.
        UiAction::Arrange | UiAction::MorePanels => {}
        UiAction::Player => editor.open_player_window(),
        UiAction::Preview => crate::toolbar::preview_slide(editor, requests),
        UiAction::Publish => editor.open_publish_dialog(),
        UiAction::SlideLayer => crate::toolbar::add_new_layer(editor),
        UiAction::Picture => crate::toolbar::insert_image(editor, requests),
        UiAction::MediaLibrary => editor.ui.show_media_library = true,
        UiAction::Screenshot => requests.push(EditorRequest::TakeScreenshot),
        UiAction::Shape => {
            editor.ui.shape_gallery_category = None;
            editor.ui.shape_gallery_spotlight = false;
            editor.ui.show_shape_gallery_window = true;
        }
        UiAction::Caption => {
            editor.ui.shape_gallery_category = Some(coursecraft_course::ShapeCategory::Callouts);
            editor.ui.shape_gallery_spotlight = false;
            editor.ui.show_shape_gallery_window = true;
        }
        UiAction::Spotlight => crate::toolbar::insert_spotlight(editor, requests),
        UiAction::Video => crate::toolbar::insert_video(editor, requests),
        UiAction::Audio => crate::toolbar::insert_audio(editor, requests),
        UiAction::RecordNarration => editor.open_record_narration(),
        UiAction::RecordWebcam => editor.open_record_webcam(),
        UiAction::WebObject => {
            editor.ui.web_error = None;
            editor.ui.web_pending_folder = None;
            editor.ui.show_web_window = true;
        }
        UiAction::Lottie => crate::toolbar::insert_lottie(editor, requests),
        UiAction::Icon => crate::icon_ui::open_picker(editor),
        UiAction::TextBox => crate::toolbar::insert_text_box(editor),
        UiAction::InsertSlideNumber => {
            let _ = crate::insert_text::insert_slide_number(editor, false);
        }
        UiAction::InsertSlideNumberOfTotal => {
            let _ = crate::insert_text::insert_slide_number(editor, true);
        }
        UiAction::InsertSymbol => crate::insert_text::open_symbol_picker(editor),
        UiAction::InsertReference => crate::insert_text::open_reference_picker(editor),
        UiAction::Table => crate::toolbar::insert_table(editor),
        UiAction::Chart => {
            crate::toolbar::insert_chart(editor, coursecraft_course::ChartKind::Column)
        }
        UiAction::ChartKind(kind) => crate::toolbar::insert_chart(editor, kind),
        UiAction::Hyperlink => text_link::open(editor),
        UiAction::Open(menu) => style_menus::run(editor, menu),
        UiAction::Button => crate::toolbar::insert_button(editor),
        UiAction::HotspotRect => {
            editor.ui.placement_tool = Some(crate::PlacementTool::Hotspot(
                coursecraft_course::HotspotObjectShape::Rect,
            ));
            editor.ui.placement_drag = None;
            editor.ui.draw = None;
        }
        UiAction::HotspotOval => {
            editor.ui.placement_tool = Some(crate::PlacementTool::Hotspot(
                coursecraft_course::HotspotObjectShape::Oval,
            ));
            editor.ui.placement_drag = None;
            editor.ui.draw = None;
        }
        UiAction::HotspotFreeform => {
            editor.ui.placement_tool = Some(crate::PlacementTool::Hotspot(
                coursecraft_course::HotspotObjectShape::Freeform,
            ));
            editor.ui.placement_drag = None;
            editor.ui.draw = None;
        }
        UiAction::Slider => drop(crate::input_insert::insert_slider(editor)),
        UiAction::Dial => drop(crate::input_insert::insert_dial(editor)),
        UiAction::InputText => drop(crate::input_insert::insert_text_entry(editor)),
        UiAction::InputCheckbox => drop(crate::input_insert::insert_checkbox(editor)),
        UiAction::InputRadio => drop(crate::input_insert::insert_radio_group(editor)),
        UiAction::Marker => drop(crate::interaction_insert::insert_marker(editor)),
        UiAction::ScrollPanel => drop(crate::interaction_insert::insert_scroll_panel(editor)),
        UiAction::Trigger => crate::toolbar::insert_trigger(editor),
        UiAction::Interaction => editor.ui.show_interaction_gallery = true,
        UiAction::Components => editor.ui.components.open = true,
        // Its menu lists the kinds; a slide with a question opens its panel.
        UiAction::Question => editor.ui.bottom_tab = crate::BottomTab::Question,
        UiAction::ResultsSlide => crate::toolbar::insert_results_slide(editor),
        UiAction::Certificate => crate::toolbar::insert_certificate_slide(editor),
        UiAction::ImportPptx => requests.push(EditorRequest::PickPptx),
        UiAction::ImportScorm => requests.push(EditorRequest::PickScorm),
        UiAction::ImportQuestions => requests.push(EditorRequest::ImportQuestionsCsv),
        UiAction::ImportDocument => editor.open_document_dialog(),
        UiAction::ImportOutline => editor.open_outline_dialog(),
        UiAction::Translations => editor.open_translations(),
        UiAction::SlideMaster => {
            editor.flush_pending_edits();
            if editor.ui.feedback_layouts_view || editor.is_component_view() {
                // From the layouts or a component to the masters: stay in Master View.
                editor.clear_mode_transients();
                editor.ui.feedback_layouts_view = false;
                editor.ui.pending_apply_feedback = None;
                editor.ui.components.editing = None;
                editor.selection.slide = editor
                    .session
                    .course
                    .masters
                    .first()
                    .map(|master| master.id.clone())
                    .unwrap_or_default();
                editor.selection.layer = None;
                editor.selection.clear_objects();
            } else {
                editor.toggle_master_view();
            }
        }
        UiAction::FeedbackLayouts => editor.enter_feedback_layouts_view(),
        UiAction::CloseFeedbackLayouts => editor.leave_feedback_layouts_view(),
        UiAction::ResetFeedbackLayout => editor.reset_feedback_layout(),
        UiAction::ApplyFeedbackLayout => editor.ask_apply_feedback_layout(),
        UiAction::CourseMap => {
            editor.flush_pending_edits();
            editor.ui.story_view = true;
            crate::dock::request_properties_tab(editor, crate::PropertiesTab::Slide);
        }
        UiAction::SlideView => {
            editor.ui.story_view = false;
            if editor.ui.master_view {
                editor.toggle_master_view();
            }
        }
        UiAction::ZoomFit => editor.ui.zoom = crate::ZoomLevel::Fit,
        UiAction::ZoomIn => editor.zoom_in(),
        UiAction::ZoomOut => editor.zoom_out(),
        UiAction::Zoom100 => editor.ui.zoom = crate::ZoomLevel::Percent100,
        UiAction::Rulers => view_toggle(
            editor,
            "show_rulers",
            !editor.session.course.editor.show_rulers,
        ),
        UiAction::Grid => view_toggle(editor, "show_grid", !editor.session.course.editor.show_grid),
        UiAction::Guides => view_toggle(
            editor,
            "show_guides",
            !editor.session.course.editor.show_guides,
        ),
        UiAction::SnapToGrid => view_toggle(
            editor,
            "snap_to_grid",
            !editor.session.course.editor.snap_to_grid,
        ),
        UiAction::SnapToGuides => editor.ui.snap_to_guides = !editor.ui.snap_to_guides,
        UiAction::FlowArrows => {
            let on = !editor.ui.prefs.flow_arrows;
            editor.set_flow_arrows(on);
            requests.push(EditorRequest::SetFlowArrows(on));
        }
        UiAction::ShowOffSlideObjects => {
            editor.set_show_off_slide_objects(!editor.ui.prefs.show_off_slide_objects);
        }
        UiAction::ShowComments => {
            let shown = crate::comments_panel::comments_shown(
                &editor.session.course,
                &editor.ui.comments_panel,
            );
            editor.ui.comments_panel.show_comments = Some(!shown);
        }
        UiAction::Panel(panel) => toggle_panel(editor, panel),
        UiAction::PanelAt(panel, section) => crate::panels::open_at(editor, panel, section),
        UiAction::EffectOptions => crate::panels::open_at(
            editor,
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectStyle),
        ),
        UiAction::ResetPanels => crate::dock::reset(editor),
        UiAction::ThemeLight => set_theme(editor, ThemePref::Light, requests),
        UiAction::ThemeDark => set_theme(editor, ThemePref::Dark, requests),
        UiAction::ThemeSystem => set_theme(editor, ThemePref::System, requests),
        UiAction::SlideSize => editor.open_slide_size_dialog(),
        UiAction::Themes => crate::theme_dialog::open_theme_colours(editor),
        UiAction::CourseInfo => {
            editor.open_course_info(crate::course_settings::CourseSettingsTab::General)
        }
        UiAction::ThemeFonts => crate::theme_dialog::open_theme_fonts_dialog(editor),
        UiAction::SlideInspector => {
            crate::dock::request_properties_tab(editor, PropertiesTab::Slide)
        }
        UiAction::AnimateInspector => {
            crate::dock::request_properties_tab(editor, PropertiesTab::Animations)
        }
        UiAction::AddMotionPath => motion_presets::add(editor, json!({})),
        UiAction::Guide => crate::report::open_link(ctx, GUIDE_URL),
        UiAction::Shortcuts => editor.ui.show_shortcuts_dialog = true,
        UiAction::Tutorials => editor.open_tutorials_picker(),
        UiAction::Welcome => {
            editor.ui.file_page.section = crate::file_page::FileSection::Start;
            editor.ui.show_welcome = true;
        }
        UiAction::GitHub => crate::report::open_link(ctx, crate::project_links::REPO_URL),
        UiAction::ReportProblem => editor.open_report(),
        UiAction::SuggestFeature => crate::report::open_feature_request(ctx),
        // The desktop app checks and reports; the web build shows the releases page.
        UiAction::CheckUpdates if editor.updates_available => {
            requests.push(EditorRequest::CheckForUpdates);
        }
        UiAction::CheckUpdates => {
            crate::report::open_link(ctx, &crate::project_links::releases_url());
        }
        UiAction::CopySystemInfo => requests.push(EditorRequest::CopySystemInfo),
        UiAction::About => editor.ui.show_about = true,
        UiAction::CourseAudio => {
            editor.open_course_info(crate::course_settings::CourseSettingsTab::Media)
        }
        UiAction::PlayClip => editor.toggle_clip_play(),
        UiAction::ConnectAgent => editor.open_agent_settings(),
        UiAction::AiSettings => editor.open_ai_settings(),
        UiAction::Automation => {
            editor.automation_enabled = !editor.automation_enabled;
            requests.push(EditorRequest::SetAutomation(editor.automation_enabled));
        }
        UiAction::Context(op) => contextual::run(editor, op, requests),
        // A gallery acts from its tiles.
        UiAction::Gallery(_) => {}
        UiAction::PreserveMaster => {
            let id = editor.selection.slide.clone();
            let preserve = !editor
                .session
                .course
                .master(&id)
                .is_some_and(|master| master.preserve);
            editor.run(
                "master.update",
                json!({ "master": id, "preserve": preserve }),
            );
        }
        UiAction::InsertPlaceholder(kind) => {
            // No selection change: the author goes on editing the master itself.
            let id = editor.selection.slide.clone();
            editor.run(
                "master.add_placeholder",
                json!({ "master": id, "kind": kind.id() }),
            );
        }
        UiAction::MasterTitle => {
            let id = editor.selection.slide.clone();
            let has_title = editor.session.course.master(&id).is_some_and(|master| {
                master.objects.iter().any(|object| {
                    object.placeholder == Some(coursecraft_course::PlaceholderKind::Title)
                })
            });
            let enabled = !has_title;
            editor.run(
                "master.set_title_placeholder",
                json!({ "master": id, "enabled": enabled }),
            );
        }
        UiAction::InsertMaster => editor.create_master(),
        UiAction::InsertLayout => {
            // Under the selected master; for a selected layout, under its master.
            if let Some(master) = crate::slides::selected_top_level_master(
                &editor.session.course,
                &editor.selection.slide,
            ) {
                crate::slides::run_layout_command(editor, "master.add_layout", &master);
            }
        }
        UiAction::DuplicateLayout => {
            let id = editor.selection.slide.clone();
            crate::slides::run_layout_command(editor, "master.duplicate_layout", &id);
        }
        // The control only opens its menu.
        UiAction::ApplyLayout => {}
        UiAction::SlideDesigns => {
            crate::design_gallery::toggle(editor, resp.map(|r| (r.id, r.rect)));
        }
        UiAction::DeleteMaster => {
            let id = editor.selection.slide.clone();
            crate::slides::request_master_delete(editor, &id);
        }
        UiAction::RenameMaster => {
            let id = editor.selection.slide.clone();
            crate::slides::start_master_rename(editor, &id);
        }
        UiAction::Effect(op) => gallery::run_effect(editor, op),
    }
}

fn view_toggle(editor: &mut Editor, key: &str, on: bool) {
    editor.run("view.set", json!({ key: on }));
}

fn toggle_panel(editor: &mut Editor, panel: crate::dock::Panel) {
    if crate::panels::is_shown(editor, panel) {
        crate::panels::close(editor, panel);
    } else {
        crate::panels::open_at(editor, panel, None);
    }
}

fn set_theme(editor: &mut Editor, pref: ThemePref, requests: &mut Vec<EditorRequest>) {
    editor.theme_pref = pref;
    requests.push(EditorRequest::SetTheme(pref));
}

/// Whether a toggle-like control shows as on.
fn ui_selected(editor: &Editor, action: UiAction) -> bool {
    let view = &editor.session.course.editor;
    match action {
        UiAction::FormatPainter => editor
            .ui
            .format_painter
            .as_ref()
            .is_some_and(|p| p.kind == crate::format_painter::PainterKind::Format),
        UiAction::AnimationPainter => editor.animation_painter_armed(),
        UiAction::TextBox => editor.ui.placement_tool == Some(crate::PlacementTool::TextBox),
        UiAction::Button => editor.ui.placement_tool == Some(crate::PlacementTool::Button),
        UiAction::HotspotRect => {
            editor.ui.placement_tool
                == Some(crate::PlacementTool::Hotspot(
                    coursecraft_course::HotspotObjectShape::Rect,
                ))
        }
        UiAction::HotspotOval => {
            editor.ui.placement_tool
                == Some(crate::PlacementTool::Hotspot(
                    coursecraft_course::HotspotObjectShape::Oval,
                ))
        }
        UiAction::HotspotFreeform => {
            editor.ui.placement_tool
                == Some(crate::PlacementTool::Hotspot(
                    coursecraft_course::HotspotObjectShape::Freeform,
                ))
        }
        UiAction::Spotlight => matches!(
            editor.ui.placement_tool,
            Some(crate::PlacementTool::Spotlight(_))
        ),
        UiAction::Shape => matches!(
            editor.ui.placement_tool,
            Some(crate::PlacementTool::Shape(_) | crate::PlacementTool::Draw(_))
        ),
        UiAction::Caption => matches!(
            editor.ui.placement_tool,
            Some(crate::PlacementTool::Shape(kind))
                if coursecraft_course::SHAPE_CATALOG
                    .iter()
                    .any(|info| info.kind == kind && info.category == coursecraft_course::ShapeCategory::Callouts)
        ),
        UiAction::StartSection => {
            crate::slides::slide_is_scene_start(&editor.session.course, &editor.selection.slide)
        }
        UiAction::HideMasterGraphics if editor.ui.master_view => editor
            .session
            .course
            .master(&editor.selection.slide)
            .is_some_and(|layout| {
                layout.hide_master_graphics && editor.session.course.is_layout(&layout.id)
            }),
        UiAction::HideMasterGraphics => {
            !editor.ui.master_view
                && editor
                    .session
                    .course
                    .play_slide(&editor.selection.slide)
                    .is_some_and(|slide| {
                        slide.hide_master_graphics
                            && slide
                                .master
                                .as_deref()
                                .is_some_and(|id| editor.session.course.master(id).is_some())
                    })
        }
        UiAction::PreserveMaster => editor
            .session
            .course
            .master(&editor.selection.slide)
            .is_some_and(|master| master.preserve),
        UiAction::MasterTitle => editor
            .session
            .course
            .master(&editor.selection.slide)
            .is_some_and(|master| {
                master.objects.iter().any(|object| {
                    object.placeholder == Some(coursecraft_course::PlaceholderKind::Title)
                })
            }),
        UiAction::CourseMap => editor.ui.story_view,
        UiAction::PlayClip => editor
            .playing_clip()
            .is_some_and(|clip| editor.selection.object.as_deref() == Some(clip)),
        UiAction::SlideView => !editor.ui.story_view && !editor.ui.master_view,
        UiAction::SlideMaster => {
            editor.ui.master_view && !editor.ui.feedback_layouts_view && !editor.is_component_view()
        }
        UiAction::FeedbackLayouts => editor.ui.feedback_layouts_view,
        UiAction::ZoomFit => editor.ui.zoom == crate::ZoomLevel::Fit,
        UiAction::Zoom100 => editor.ui.zoom == crate::ZoomLevel::Percent100,
        UiAction::Rulers => view.show_rulers,
        UiAction::Grid => view.show_grid,
        UiAction::Guides => view.show_guides,
        UiAction::SnapToGrid => view.snap_to_grid,
        UiAction::SnapToGuides => editor.ui.snap_to_guides,
        UiAction::FlowArrows => editor.ui.prefs.flow_arrows,
        UiAction::ShowOffSlideObjects => editor.ui.prefs.show_off_slide_objects,
        UiAction::ShowComments => {
            crate::comments_panel::comments_shown(&editor.session.course, &editor.ui.comments_panel)
        }
        UiAction::Panel(panel) => crate::panels::is_shown(editor, panel),
        UiAction::ThemeLight => editor.theme_pref == ThemePref::Light,
        UiAction::ThemeDark => editor.theme_pref == ThemePref::Dark,
        UiAction::ThemeSystem => editor.theme_pref == ThemePref::System,
        UiAction::Automation => editor.automation_available && editor.automation_enabled,
        UiAction::Context(op) => contextual::selected(editor, op),
        UiAction::Effect(op) => gallery::effect_selected(editor, op),
        _ => false,
    }
}

/// Draw the ribbon into `ui` (a top panel of [`height`]).
pub fn show(editor: &mut Editor, ui: &mut Ui, requests: &mut Vec<EditorRequest>) {
    if spec::tab(editor.ui.ribbon.tab).is_none() {
        editor.ui.ribbon.tab = "home";
    }
    follow_master_view(editor);
    if !collapse_shortcut_blocked(editor, ui.ctx())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F1))
    {
        editor.ui.ribbon.collapsed = !editor.ui.ribbon.collapsed;
    }
    contextual::follow_selection(editor);
    let metrics = measure_metrics(ui.ctx(), editor);
    let widths_key = (
        crate::i18n::current(),
        coursecraft_render::font_epoch(ui.ctx()),
    );
    if editor.ui.ribbon.group_widths_key != Some(widths_key) {
        editor.ui.ribbon.group_widths.clear();
        editor.ui.ribbon.group_widths_key = Some(widths_key);
    }
    editor.ui.ribbon.rect = ui.max_rect();
    refresh_text_state(editor);
    tab_strip(editor, ui, metrics.strip_h, requests);
    if editor.ui.ribbon.collapsed {
        return;
    }
    let Some(tab) = spec::tab(editor.ui.ribbon.tab) else {
        return;
    };
    let area = Rect::from_min_max(
        pos2(
            ui.max_rect().min.x,
            ui.max_rect().min.y + metrics.strip_h + 2.0,
        ),
        ui.max_rect().max,
    );
    let available = (area.width() - 16.0).max(SHRUNK_W);
    let mut body = ui.new_child(egui::UiBuilder::new().max_rect(area));
    egui::ScrollArea::horizontal()
        .id_salt("ribbon_groups")
        .show(&mut body, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                show_tab(editor, ui, tab, available, metrics, requests);
            });
        });
}

/// Ctrl+F1 leaves the ribbon alone while a text field has focus, a modal dialog
/// or the File page is open, like the other file shortcuts.
fn collapse_shortcut_blocked(editor: &Editor, ctx: &egui::Context) -> bool {
    ctx.egui_wants_keyboard_input()
        || editor.ui.inline_edit.is_some()
        || editor.ui.show_welcome
        || editor.ui.file_page.open
        || editor.ui.show_shortcuts_dialog
        || editor.ui.command_search.open
        || crate::dialog::any_open(ctx)
}

/// Master View opens on the Slide Master tab and shows only the tabs that
/// apply to masters; leaving it goes back to Home.
fn follow_master_view(editor: &mut Editor) {
    let tab = editor.ui.ribbon.tab;
    let was = editor.ui.ribbon.in_master;
    let was_feedback = editor.ui.ribbon.in_feedback_layouts;
    let now = editor.ui.master_view;
    editor.ui.ribbon.in_master = now;
    let feedback = editor.ui.feedback_layouts_view;
    editor.ui.ribbon.in_feedback_layouts = feedback;
    if now && editor.is_component_view() {
        // No tab of its own: Home and Insert first, without the masters' controls.
        if !spec::FEEDBACK_STRIP.contains(&tab) && spec::context_tab_of(tab).is_none() {
            editor.ui.ribbon.tab = "home";
        }
    } else if now {
        let (first, strip) = if feedback {
            (spec::FEEDBACK_TAB.id, spec::FEEDBACK_STRIP)
        } else {
            (spec::MASTER_TAB.id, spec::MASTER_STRIP)
        };
        let shown = tab == first || strip.contains(&tab) || spec::context_tab_of(tab).is_some();
        if !was || was_feedback != feedback || !shown || tab == other_mode_tab(feedback) {
            editor.ui.ribbon.tab = first;
        }
    } else if tab == spec::MASTER_TAB.id || tab == spec::FEEDBACK_TAB.id {
        editor.ui.ribbon.tab = "home";
    }
}

/// The first tab of the mode that is not open: it must not stay selected.
fn other_mode_tab(feedback: bool) -> &'static str {
    if feedback {
        spec::MASTER_TAB.id
    } else {
        spec::FEEDBACK_TAB.id
    }
}

/// The main tabs of the strip now, in order.
fn main_tabs(editor: &Editor) -> Vec<&'static Tab> {
    if editor.ui.feedback_layouts_view {
        std::iter::once(&spec::FEEDBACK_TAB)
            .chain(
                spec::TABS
                    .iter()
                    .filter(|t| spec::FEEDBACK_STRIP.contains(&t.id)),
            )
            .collect()
    } else if editor.is_component_view() {
        spec::TABS
            .iter()
            .filter(|t| spec::FEEDBACK_STRIP.contains(&t.id))
            .collect()
    } else if editor.ui.master_view {
        std::iter::once(&spec::MASTER_TAB)
            .chain(
                spec::TABS
                    .iter()
                    .filter(|t| spec::MASTER_STRIP.contains(&t.id)),
            )
            .collect()
    } else {
        spec::TABS.iter().collect()
    }
}

/// Maximum number of custom items a user can pin to the Quick Access Toolbar.
const MAX_QUICK_ACCESS: usize = 12;

/// Everyday ribbon item ids offered as quick toggles in Customize ▾.
const QUICK_ACCESS_DEFAULTS: &[&str] = &[
    "slide.new",
    "publish.preview",
    "publish.publish",
    "publish.player",
    "font.spelling",
];

/// Keep only unique, valid, pinnable ribbon item ids up to [`MAX_QUICK_ACCESS`].
pub(crate) fn sanitize_quick_access(ids: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(ids.len().min(MAX_QUICK_ACCESS));
    for id in ids {
        if out.len() >= MAX_QUICK_ACCESS {
            break;
        }
        if spec::find_item(id).is_some_and(Item::can_pin_to_quick_access)
            && !out.iter().any(|existing| existing == id)
        {
            out.push(id.clone());
        }
    }
    out
}

fn resolved_quick_access(editor: &Editor) -> Vec<&'static Item> {
    let mut out = Vec::with_capacity(editor.ui.ribbon.quick_access.len().min(MAX_QUICK_ACCESS));
    for id in &editor.ui.ribbon.quick_access {
        if out.len() >= MAX_QUICK_ACCESS {
            break;
        }
        if let Some(item) = spec::find_item(id).filter(|item| item.can_pin_to_quick_access())
            && !out
                .iter()
                .any(|existing: &&'static Item| existing.id == item.id)
        {
            out.push(item);
        }
    }
    out
}

fn is_pinned_quick_access(editor: &Editor, id: &str) -> bool {
    editor.ui.ribbon.quick_access.iter().any(|p| p == id)
}

fn pin_quick_access(editor: &mut Editor, id: &str) {
    if !spec::find_item(id).is_some_and(Item::can_pin_to_quick_access) {
        return;
    }
    let mut clean = sanitize_quick_access(&editor.ui.ribbon.quick_access);
    if clean.iter().any(|p| p == id) || clean.len() >= MAX_QUICK_ACCESS {
        return;
    }
    clean.push(id.to_owned());
    editor.ui.ribbon.quick_access = clean;
}

fn unpin_quick_access(editor: &mut Editor, id: &str) {
    editor.ui.ribbon.quick_access.retain(|p| p != id);
}

fn toggle_quick_access(editor: &mut Editor, id: &str) {
    if is_pinned_quick_access(editor, id) {
        unpin_quick_access(editor, id);
    } else {
        pin_quick_access(editor, id);
    }
}

fn reset_quick_access(editor: &mut Editor) {
    editor.ui.ribbon.quick_access.clear();
}

fn show_pinned_quick_access_button(
    editor: &mut Editor,
    bar: &mut Ui,
    item: &'static Item,
    requests: &mut Vec<EditorRequest>,
) {
    let blocked = spec::quick_access_blocked(
        item.id,
        editor.ui.story_view,
        editor.ui.master_view && !editor.is_component_view(),
        editor.ui.feedback_layouts_view,
    );
    let state = availability(editor, item.action, blocked);
    let enabled = state.is_ok();
    let label = item_label(item);
    let tip = tooltip(
        bar.ctx(),
        label,
        shortcut_of(item.action),
        help::effective_help(item),
        &state,
    );
    let icon = item_icon(editor, item);
    let resp = match icon_painter(item) {
        Some(paint) => crate::widgets::icon_button_painted(bar, icon, paint, enabled, &tip),
        None => crate::widgets::icon_button_enabled_reason(bar, icon, enabled, &tip, &tip),
    };
    let menu_only = is_menu_only(item);
    let text_menu_only = matches!(item.action, Action::Text(op) if op.main_opens());
    if enabled && !menu_only && !text_menu_only && resp.clicked() {
        run(editor, item.action, &resp, requests);
    }
    if menu_only {
        widgets::split_popup(&resp, &resp, enabled).show(|ui| {
            menu(editor, ui, item, blocked, requests);
        });
    } else if let Action::Text(op) = item.action
        && op.main_opens()
    {
        widgets::split_popup(&resp, &resp, enabled).show(|ui| text_menu(editor, ui, op));
    }
    let open_ctx = resp.secondary_clicked()
        || (!enabled && resp.contains_pointer() && bar.input(|i| i.pointer.secondary_clicked()));
    let id = item.id;
    egui::Popup::context_menu(&resp)
        .open_memory(open_ctx.then_some(egui::SetOpenCommand::Bool(true)))
        .show(|ui| {
            if ui.button(tl!("Remove from Quick Access Toolbar")).clicked() {
                unpin_quick_access(editor, id);
                ui.close();
            }
        });
}

fn show_customize_menu(editor: &mut Editor, ui: &mut Ui) {
    let pinned_items = resolved_quick_access(editor);
    let full = pinned_items.len() >= MAX_QUICK_ACCESS;
    for id in QUICK_ACCESS_DEFAULTS {
        let Some(item) = spec::find_item(id).filter(|item| item.can_pin_to_quick_access()) else {
            continue;
        };
        let pinned = pinned_items.iter().any(|p| p.id == item.id);
        let at_limit = !pinned && full;
        let btn =
            egui::Button::new(item_label(item)).shortcut_text(if pinned { "✓" } else { "" });
        if ui
            .add_enabled(!at_limit, btn)
            .on_disabled_hover_text(tl!("Quick Access Toolbar is full"))
            .clicked()
        {
            toggle_quick_access(editor, item.id);
            ui.close();
        }
    }
    let extra_pinned: Vec<&'static Item> = pinned_items
        .into_iter()
        .filter(|item| !QUICK_ACCESS_DEFAULTS.contains(&item.id))
        .collect();
    if !extra_pinned.is_empty() {
        ui.separator();
        for item in extra_pinned {
            let btn = egui::Button::new(item_label(item)).shortcut_text("✓");
            if ui.add(btn).clicked() {
                unpin_quick_access(editor, item.id);
                ui.close();
            }
        }
    }
    ui.separator();
    let has_custom = !editor.ui.ribbon.quick_access.is_empty();
    let reset_btn = ui
        .add_enabled(
            has_custom,
            egui::Button::new(tl!("Reset Quick Access Toolbar")),
        )
        .on_disabled_hover_text(tl!("Quick Access Toolbar is already set to defaults"));
    if reset_btn.clicked() {
        reset_quick_access(editor);
        ui.close();
    }
}

/// The quick access toolbar: Save, Undo, Redo, Undo History, pinned items, and Customize ▾,
/// left of the tab strip. Returns its right edge.
fn quick_access(
    editor: &mut Editor,
    ui: &mut Ui,
    strip_h: f32,
    requests: &mut Vec<EditorRequest>,
) -> f32 {
    let rtl = crate::i18n::is_rtl();
    let top = ui.max_rect().min;
    let max_x = ui.max_rect().max.x;
    let pinned = resolved_quick_access(editor);
    let button_count = 4 + pinned.len() + 1;
    let desired_w = (button_count as f32) * 28.0 + 10.0;
    let max_w = (ui.available_width() * 0.42).max(160.0);
    let bar_w = desired_w.min(max_w);
    let rect = if rtl {
        Rect::from_min_size(pos2(max_x - bar_w, top.y), vec2(bar_w, strip_h))
    } else {
        Rect::from_min_size(top, vec2(bar_w, strip_h))
    };
    let mut bar = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(crate::i18n::row_layout()),
    );
    bar.spacing_mut().item_spacing.x = 2.0;
    let save_tip = format!(
        "{} ({})",
        tl!("Save"),
        crate::menu::shortcut_label(ui.ctx(), "Ctrl+S")
    );
    let save_tip = if editor.file_ops_available {
        save_tip
    } else {
        tl!(crate::menu::FILE_OPS_DISABLED_MSG).to_owned()
    };
    let save_resp = crate::widgets::icon_button_enabled(
        &mut bar,
        Icon::FloppyDisk,
        editor.file_ops_available,
        &save_tip,
    );
    if crate::tutorials::is_recording(ui.ctx()) {
        crate::tutorials::record_top_bar(ui.ctx(), "quick_access.save", save_resp.rect);
    }
    if save_resp.clicked() {
        editor.flush_pending_edits();
        requests.push(EditorRequest::Save);
    }
    let undo_step = editor.session.undo_names().first().map(|s| (*s).to_owned());
    let redo_step = editor.session.redo_names().first().map(|s| (*s).to_owned());
    for (id, icon, label, shortcut, step_name, disabled_reason) in [
        (
            "edit.undo",
            Icon::ArrowCounterClockwise,
            "Undo",
            "Ctrl+Z",
            undo_step,
            tl!("Nothing to undo"),
        ),
        (
            "edit.redo",
            Icon::ArrowClockwise,
            "Redo",
            "Ctrl+Y",
            redo_step,
            tl!("Nothing to redo"),
        ),
    ] {
        let params = crate::menu::adapter(editor, id);
        let action_label = match step_name.as_deref() {
            Some(step) => crate::menu::format_undo_redo_label(label, step),
            None => tl!(label).to_owned(),
        };
        let tip = format!(
            "{action_label} ({})",
            crate::menu::shortcut_label(ui.ctx(), shortcut)
        );
        let btn_resp = crate::widgets::icon_button_enabled_reason(
            &mut bar,
            crate::i18n::mirror_icon(icon),
            params.is_some(),
            &tip,
            disabled_reason,
        );
        if crate::tutorials::is_recording(ui.ctx()) {
            let key = if id == "edit.undo" {
                "quick_access.undo"
            } else {
                "quick_access.redo"
            };
            crate::tutorials::record_top_bar(ui.ctx(), key, btn_resp.rect);
        }
        if btn_resp.clicked()
            && let Some(params) = params
        {
            if id == "edit.undo" {
                // What is typed and not yet left is stored first, so Undo takes back that.
                editor.flush_pending_edits();
            }
            editor.run(id, params);
        }
    }
    if crate::widgets::icon_button(&mut bar, Icon::ListBullets, tl!("Undo History…")).clicked() {
        editor.ui.show_history = true;
    }
    for item in pinned {
        if bar.available_width() < 56.0 {
            break;
        }
        show_pinned_quick_access_button(editor, &mut bar, item, requests);
    }
    let customize_resp = crate::widgets::icon_button(
        &mut bar,
        Icon::CaretDown,
        tl!("Customise Quick Access Toolbar"),
    );
    widgets::split_popup(&customize_resp, &customize_resp, true)
        .show(|ui| show_customize_menu(editor, ui));
    if rtl {
        let left = bar.min_rect().min.x - 6.0;
        ui.painter().line_segment(
            [
                pos2(left + 3.0, top.y + 6.0),
                pos2(left + 3.0, top.y + strip_h - 6.0),
            ],
            egui::Stroke::new(1.0, coursecraft_render::palette(ui.ctx()).border),
        );
        left
    } else {
        let right = bar.min_rect().max.x + 6.0;
        ui.painter().line_segment(
            [
                pos2(right - 3.0, top.y + 6.0),
                pos2(right - 3.0, top.y + strip_h - 6.0),
            ],
            egui::Stroke::new(1.0, coursecraft_render::palette(ui.ctx()).border),
        );
        right
    }
}

enum TabOverflowEntry {
    File,
    Main(&'static Tab),
    Context {
        tab: &'static spec::ContextTab,
        caption: &'static str,
    },
}

struct TabContextGroup {
    context: spec::Context,
    caption: &'static str,
    caption_w: f32,
    tabs: Vec<(&'static spec::ContextTab, f32)>,
}

fn measure_tab_strip_groups(
    editor: &Editor,
    ui: &Ui,
    caption_font: &FontId,
    measure_tab_w: impl Fn(&Ui, &str) -> f32,
) -> Vec<TabContextGroup> {
    let visible = contextual::visible_tabs(editor);
    let mut ctx_groups = Vec::new();
    let mut gi = 0;
    while let Some(first) = visible.get(gi) {
        let context = first.context;
        let tabs: Vec<(&'static spec::ContextTab, f32)> = visible[gi..]
            .iter()
            .take_while(|t| t.context == context)
            .map(|&t| (t, measure_tab_w(ui, tl!(t.tab.label))))
            .collect();
        gi += tabs.len();
        let caption = tl!(context.caption());
        let caption_w = ui
            .painter()
            .layout_no_wrap(
                caption.to_owned(),
                caption_font.clone(),
                egui::Color32::WHITE,
            )
            .size()
            .x
            + 12.0;
        ctx_groups.push(TabContextGroup {
            context,
            caption,
            caption_w,
            tabs,
        });
    }
    ctx_groups
}

fn render_tab_overflow_menu(
    editor: &mut Editor,
    ui: &mut Ui,
    overflow: &[TabOverflowEntry],
    more_w: f32,
    strip_h: f32,
    x: &mut f32,
) {
    let rtl = crate::i18n::is_rtl();
    let p = coursecraft_render::palette(ui.ctx());
    let top = ui.max_rect().min;
    let more_label = tl!("More tabs");
    let active_in_overflow = overflow.iter().any(|entry| match entry {
        TabOverflowEntry::File => false,
        TabOverflowEntry::Main(t) => editor.ui.ribbon.tab == t.id,
        TabOverflowEntry::Context { tab, .. } => editor.ui.ribbon.tab == tab.tab.id,
    });
    let more_rect = if rtl {
        let r = Rect::from_min_size(pos2(*x - more_w, top.y + 2.0), vec2(more_w, strip_h - 4.0));
        *x -= more_w + 4.0;
        r
    } else {
        let r = Rect::from_min_size(pos2(*x, top.y + 2.0), vec2(more_w, strip_h - 4.0));
        *x += more_w + 4.0;
        r
    };
    let resp = ui.interact(
        more_rect,
        ui.scope_id().with("ribbon_tab_more"),
        Sense::click(),
    );
    if crate::tutorials::is_recording(ui.ctx()) {
        crate::tutorials::record_top_bar(ui.ctx(), "ribbon.more_tabs", resp.rect);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, more_label));
    let radius = egui::CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
    if resp.hovered() || active_in_overflow {
        ui.painter().rect_filled(more_rect, radius, p.hover);
    }
    let icon_color = if active_in_overflow || resp.hovered() {
        p.text
    } else {
        p.text_secondary
    };
    ui.painter().text(
        more_rect.center(),
        Align2::CENTER_CENTER,
        crate::i18n::mirror_icon(Icon::CaretRight)
            .codepoint()
            .to_string(),
        FontId::new(13.0, egui::FontFamily::Name("phosphor".into())),
        icon_color,
    );
    if active_in_overflow {
        ui.painter().rect_filled(
            Rect::from_center_size(
                pos2(more_rect.center().x, more_rect.max.y),
                vec2((more_rect.width() - 8.0).max(8.0), 2.5),
            ),
            egui::CornerRadius::same(1),
            p.accent,
        );
    }
    crate::widgets::paint_focus_ring(ui, more_rect, radius, &resp);
    let resp = crate::widgets::with_pointer(resp, true).on_hover_text(more_label);
    egui::Popup::menu(&resp).show(|ui| {
        for entry in overflow {
            match entry {
                TabOverflowEntry::File => {
                    if ui.button(tl!("File")).clicked() {
                        crate::file_page::open(editor);
                        ui.close();
                    }
                }
                TabOverflowEntry::Main(tab) => {
                    let active = editor.ui.ribbon.tab == tab.id;
                    let resp = ui.selectable_label(active, tab_label(tab));
                    resp.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Tab, true, active, tab_label(tab))
                    });
                    if resp.clicked() {
                        editor.ui.ribbon.tab = tab.id;
                        editor.ui.ribbon.collapsed = false;
                        editor.ui.ribbon.tab_opened = Some((tab.id, ui.input(|i| i.time)));
                        ui.close();
                    }
                }
                TabOverflowEntry::Context { tab, caption } => {
                    let active = editor.ui.ribbon.tab == tab.tab.id;
                    let label = format!("{caption}: {}", tl!(tab.tab.label));
                    let resp = ui.selectable_label(active, &label);
                    resp.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Tab, true, active, &label)
                    });
                    if resp.clicked() {
                        editor.ui.ribbon.tab = tab.tab.id;
                        editor.ui.ribbon.collapsed = false;
                        editor.ui.ribbon.tab_opened = Some((tab.tab.id, ui.input(|i| i.time)));
                        ui.close();
                    }
                }
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn render_tab_context_group(
    editor: &mut Editor,
    ui: &mut Ui,
    group: TabContextGroup,
    strip_h: f32,
    caption_font: &FontId,
    tab_budget: f32,
    used: &mut f32,
    stopped: &mut bool,
    overflow: &mut Vec<TabOverflowEntry>,
    x: &mut f32,
    show_caption: bool,
    tab_layout: impl Fn(&Ui, &mut f32, &str) -> (Rect, f32),
) {
    let TabContextGroup {
        context,
        caption,
        caption_w,
        tabs,
    } = group;
    let caption_w = if show_caption { caption_w } else { 0.0 };
    let mut fitting_tabs: Vec<&'static spec::ContextTab> = Vec::new();
    if !*stopped {
        let mut trial = *used + 2.0 + caption_w;
        for (t, w) in &tabs {
            if !*stopped && trial + w + 2.0 <= tab_budget {
                trial += w + 2.0;
                fitting_tabs.push(t);
            } else {
                *stopped = true;
                overflow.push(TabOverflowEntry::Context { tab: t, caption });
            }
        }
        if !fitting_tabs.is_empty() {
            *used = trial + 2.0;
        }
    } else {
        for (t, _) in &tabs {
            overflow.push(TabOverflowEntry::Context { tab: t, caption });
        }
    }
    if fitting_tabs.is_empty() {
        return;
    }
    let rtl = crate::i18n::is_rtl();
    let top = ui.max_rect().min;
    let color = contextual::caption_color(context, coursecraft_render::theme_mode(ui.ctx()));
    let (block, rects, align, label_x) = if rtl {
        let block_max = *x - 2.0;
        *x = block_max - caption_w;
        let mut rects = Vec::new();
        for t in &fitting_tabs {
            rects.push(tab_layout(ui, x, tl!(t.tab.label)));
        }
        let block = Rect::from_min_max(
            pos2(*x, top.y + 1.0),
            pos2(block_max, top.y + strip_h - 1.0),
        );
        *x -= 2.0;
        (block, rects, Align2::RIGHT_CENTER, block.max.x - 6.0)
    } else {
        let block_min = *x + 2.0;
        *x = block_min + caption_w;
        let mut rects = Vec::new();
        for t in &fitting_tabs {
            rects.push(tab_layout(ui, x, tl!(t.tab.label)));
        }
        let block = Rect::from_min_max(
            pos2(block_min, top.y + 1.0),
            pos2(*x, top.y + strip_h - 1.0),
        );
        *x += 2.0;
        (block, rects, Align2::LEFT_CENTER, block.min.x + 6.0)
    };
    ui.painter().rect_filled(
        block,
        egui::CornerRadius::same(coursecraft_render::RADIUS_SM as u8),
        color.gamma_multiply(0.16),
    );
    ui.painter().rect_filled(
        Rect::from_min_size(block.min, vec2(block.width(), 2.0)),
        egui::CornerRadius::same(1),
        color,
    );
    if show_caption {
        ui.painter().text(
            pos2(label_x, block.center().y),
            align,
            caption,
            caption_font.clone(),
            color,
        );
    }
    for (t, (r, overhang)) in fitting_tabs.iter().zip(rects) {
        strip_tab(editor, ui, r, overhang, &t.tab, Some(caption));
    }
}

fn tab_strip(editor: &mut Editor, ui: &mut Ui, strip_h: f32, requests: &mut Vec<EditorRequest>) {
    let rtl = crate::i18n::is_rtl();
    let p = coursecraft_render::palette(ui.ctx());
    let font = FontId::proportional(13.0);
    let caption_font = FontId::proportional(10.0);
    let top = ui.max_rect().min;
    let mut strip_min_x = ui.max_rect().min.x + 6.0;
    let raw_strip_max_x = ui.max_rect().max.x - 6.0;
    let qa_edge = quick_access(editor, ui, strip_h, requests);
    let mut x = if rtl { qa_edge - 4.0 } else { qa_edge + 4.0 };

    let tab_layout = |ui: &Ui, x: &mut f32, label: &str| {
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font.clone(), p.text);
        let bounds = galley.rect.union(galley.mesh_bounds);
        let left_overhang = (-bounds.min.x).max(0.0);
        let visual_w = galley.size().x.max(bounds.width()) + left_overhang;
        let w = visual_w + 20.0;
        let r = if rtl {
            let r = Rect::from_min_size(pos2(*x - w, top.y + 1.0), vec2(w, strip_h - 2.0));
            *x -= w + 2.0;
            r
        } else {
            let r = Rect::from_min_size(pos2(*x, top.y + 1.0), vec2(w, strip_h - 2.0));
            *x += w + 2.0;
            r
        };
        (r, left_overhang)
    };
    let measure_tab_w = |ui: &Ui, label: &str| -> f32 {
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font.clone(), p.text);
        let bounds = galley.rect.union(galley.mesh_bounds);
        let left_overhang = (-bounds.min.x).max(0.0);
        galley.size().x.max(bounds.width()) + left_overhang + 20.0
    };
    let search_icon_w = ui
        .painter()
        .layout_no_wrap(
            Icon::MagnifyingGlass.codepoint().to_string(),
            FontId::new(13.0, egui::FontFamily::Name("phosphor".into())),
            p.text_secondary,
        )
        .size()
        .x;
    let min_search_w = (strip_h - 4.0).max(search_icon_w + 10.0) + 8.0;

    let file = tl!("File");
    let file_w = measure_tab_w(ui, file);
    let main_list = main_tabs(editor);
    let main_ws: Vec<f32> = main_list
        .iter()
        .map(|tab| measure_tab_w(ui, tab_label(tab)))
        .collect();
    let ctx_groups = measure_tab_strip_groups(editor, ui, &caption_font, measure_tab_w);

    let main_total_w: f32 = file_w + 2.0 + main_ws.iter().map(|w| w + 2.0).sum::<f32>();
    let mut captions_w = 0.0_f32;
    let mut ctx_tabs_w = 0.0_f32;
    for group in &ctx_groups {
        captions_w += group.caption_w;
        ctx_tabs_w += 4.0 + group.tabs.iter().map(|(_, w)| w + 2.0).sum::<f32>();
    }
    let raw_avail = if rtl {
        (x - strip_min_x).max(0.0)
    } else {
        (raw_strip_max_x - x).max(0.0)
    };
    let fit = strip::fit(
        (raw_avail - main_total_w).max(0.0),
        ctx_tabs_w + captions_w,
        captions_w,
        strip::buttons_width(ui, true),
        strip::buttons_width(ui, false),
    );
    let buttons_edge = strip::show(editor, ui, fit.labels, requests);
    if rtl {
        strip_min_x = strip_min_x.max(buttons_edge + 6.0);
    }
    let strip_max_x = if rtl {
        raw_strip_max_x
    } else {
        buttons_edge - 6.0
    };
    let avail_total = if rtl {
        (x - strip_min_x).max(0.0)
    } else {
        (strip_max_x - x).max(0.0)
    };

    let mut total_w = main_total_w;
    for group in &ctx_groups {
        let cap_w = if fit.captions { group.caption_w } else { 0.0 };
        total_w += 2.0 + cap_w;
        for &(_, w) in &group.tabs {
            total_w += w + 2.0;
        }
        total_w += 2.0;
    }

    let has_overflow = total_w + min_search_w > avail_total;
    let more_w = (strip_h - 2.0).max(24.0);
    let more_reserve = if has_overflow { more_w + 6.0 } else { 0.0 };
    let tab_budget = if has_overflow {
        (avail_total - min_search_w - more_reserve).max(0.0)
    } else {
        f32::INFINITY
    };
    let mut used = 0.0_f32;
    let mut stopped = false;
    let mut overflow: Vec<TabOverflowEntry> = Vec::new();

    // File: opens the full-window File page (ribbon.md › File).
    if used + file_w + 2.0 <= tab_budget {
        used += file_w + 2.0;
        let (r, file_overhang) = tab_layout(ui, &mut x, file);
        let resp = ui.interact(r, ui.scope_id().with("ribbon_tab_file"), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Tab, true, file));
        // Solid accent steps, as on primary buttons (a transparent fade read as lighter, not darker).
        let fill = if resp.is_pointer_button_down_on() {
            p.accent_pressed
        } else if resp.hovered() {
            p.accent_hover
        } else {
            p.accent
        };
        let file_radius = egui::CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
        ui.painter().rect_filled(r.shrink(2.0), file_radius, fill);
        ui.painter().text(
            pos2(r.center().x + file_overhang * 0.5, r.center().y),
            Align2::CENTER_CENTER,
            file,
            font.clone(),
            crate::file_page::ON_ACCENT,
        );
        crate::widgets::paint_focus_ring(ui, r.shrink(2.0), file_radius, &resp);
        if crate::widgets::with_pointer(resp, true)
            .on_hover_text(tl!("New, open, save, import, export and publish"))
            .clicked()
        {
            crate::file_page::open(editor);
        }
    } else {
        stopped = true;
        overflow.push(TabOverflowEntry::File);
    }

    for (tab, w) in main_list.iter().copied().zip(main_ws) {
        if !stopped && used + w + 2.0 <= tab_budget {
            used += w + 2.0;
            let (r, overhang) = tab_layout(ui, &mut x, tab_label(tab));
            strip_tab(editor, ui, r, overhang, tab, None);
        } else {
            stopped = true;
            overflow.push(TabOverflowEntry::Main(tab));
        }
    }

    // Contextual tabs, right of Help, each context under its coloured caption.
    for group in ctx_groups {
        render_tab_context_group(
            editor,
            ui,
            group,
            strip_h,
            &caption_font,
            tab_budget,
            &mut used,
            &mut stopped,
            &mut overflow,
            &mut x,
            fit.captions,
            tab_layout,
        );
    }

    if !overflow.is_empty() {
        render_tab_overflow_menu(editor, ui, &overflow, more_w, strip_h, &mut x);
    }

    let search_end_x = if rtl { strip_min_x } else { strip_max_x };
    tab_strip_search_button(editor, ui, x, strip_h, !overflow.is_empty(), search_end_x);
}

/// Compact Command Search button on the tab strip, left of Preview and Publish
/// (right of Preview and Publish in RTL). Shrinks to icon-only or hides when narrow.
fn tab_strip_search_button(
    editor: &mut Editor,
    ui: &mut Ui,
    tabs_edge_x: f32,
    strip_h: f32,
    force_icon_only: bool,
    end_x: f32,
) {
    let rtl = crate::i18n::is_rtl();
    let p = coursecraft_render::palette(ui.ctx());
    let top = ui.max_rect().min;
    let avail = if rtl {
        ((tabs_edge_x - 8.0) - end_x).max(0.0)
    } else {
        (end_x - (tabs_edge_x + 8.0)).max(0.0)
    };

    let icon_font = FontId::new(13.0, egui::FontFamily::Name("phosphor".into()));
    let label_font = FontId::proportional(12.0);
    let hint_font = FontId::proportional(11.0);

    let icon_galley = ui.painter().layout_no_wrap(
        Icon::MagnifyingGlass.codepoint().to_string(),
        icon_font,
        p.text_secondary,
    );
    let label_galley = ui.painter().layout_no_wrap(
        tl!("Search").to_owned(),
        label_font,
        egui::Color32::PLACEHOLDER,
    );
    let raw_hint = crate::menu::shortcut_label(ui.ctx(), "Ctrl+K");
    let hint_text = if rtl {
        crate::i18n::ltr(&raw_hint)
    } else {
        raw_hint
    };
    let hint_galley = ui
        .painter()
        .layout_no_wrap(hint_text, hint_font, p.text_tertiary);

    let pad_x = 8.0;
    let gap = 5.0;
    let hint_gap = 8.0;
    let icon_w = icon_galley.size().x;
    let full_w =
        pad_x * 2.0 + icon_w + gap + label_galley.size().x + hint_gap + hint_galley.size().x;
    let compact_w = pad_x * 2.0 + icon_w + gap + label_galley.size().x;
    let icon_only_w = (strip_h - 4.0).max(icon_w + 10.0);

    let (btn_w, show_label, show_hint) = if force_icon_only {
        if avail >= icon_only_w {
            (icon_only_w, false, false)
        } else {
            return;
        }
    } else if avail >= full_w {
        (full_w, true, true)
    } else if avail >= compact_w {
        (compact_w, true, false)
    } else if avail >= icon_only_w {
        (icon_only_w, false, false)
    } else {
        return;
    };

    let btn_rect = if rtl {
        Rect::from_min_size(pos2(end_x, top.y + 3.0), vec2(btn_w, strip_h - 6.0))
    } else {
        Rect::from_min_size(pos2(end_x - btn_w, top.y + 3.0), vec2(btn_w, strip_h - 6.0))
    };
    let resp = ui.interact(
        btn_rect,
        ui.scope_id().with("ribbon_command_search"),
        Sense::click(),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Search")));

    let search_radius = egui::CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
    let (fill, border) = if resp.hovered() {
        (p.hover, p.border_strong)
    } else {
        (p.input, p.border)
    };
    ui.painter().rect(
        btn_rect,
        search_radius,
        fill,
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    crate::widgets::paint_focus_ring(ui, btn_rect, search_radius, &resp);

    let cy = btn_rect.center().y;
    if show_label {
        let label_color = if resp.hovered() {
            p.text
        } else {
            p.text_secondary
        };
        if rtl {
            let mut cursor_x = btn_rect.max.x - pad_x;
            cursor_x -= icon_w;
            ui.painter().galley(
                pos2(cursor_x, cy - icon_galley.size().y * 0.5),
                icon_galley,
                p.text_secondary,
            );
            cursor_x -= gap + label_galley.size().x;
            ui.painter().galley(
                pos2(cursor_x, cy - label_galley.size().y * 0.5),
                label_galley,
                label_color,
            );
            if show_hint {
                let hint_x = btn_rect.min.x + pad_x;
                ui.painter().galley(
                    pos2(hint_x, cy - hint_galley.size().y * 0.5),
                    hint_galley,
                    p.text_tertiary,
                );
            }
        } else {
            let mut cursor_x = btn_rect.min.x + pad_x;
            ui.painter().galley(
                pos2(cursor_x, cy - icon_galley.size().y * 0.5),
                icon_galley,
                p.text_secondary,
            );
            cursor_x += icon_w + gap;
            ui.painter().galley(
                pos2(cursor_x, cy - label_galley.size().y * 0.5),
                label_galley,
                label_color,
            );
            if show_hint {
                let hint_x = btn_rect.max.x - pad_x - hint_galley.size().x;
                ui.painter().galley(
                    pos2(hint_x, cy - hint_galley.size().y * 0.5),
                    hint_galley,
                    p.text_tertiary,
                );
            }
        }
    } else {
        let icon_pos = pos2(
            btn_rect.center().x - icon_galley.size().x * 0.5,
            cy - icon_galley.size().y * 0.5,
        );
        ui.painter().galley(icon_pos, icon_galley, p.text_secondary);
    }

    let tip = format!(
        "{} ({})",
        tl!("Command search"),
        crate::menu::shortcut_label(ui.ctx(), "Ctrl+K")
    );
    if crate::widgets::with_pointer(resp, true)
        .on_hover_text(tip)
        .clicked()
    {
        editor.ui.command_search.open_fresh();
    }
}

/// Localized label for a ribbon tab, with context for words that have two meanings.
pub(crate) fn tab_label(tab: &Tab) -> &'static str {
    if tab.label == "Format" {
        crate::tc!("verb", "Format")
    } else {
        tl!(tab.label)
    }
}

/// Localized label for a ribbon item, with context for words that have two meanings.
pub(crate) fn item_label(item: &Item) -> &'static str {
    match item.label {
        "Characters" => crate::tc!("people", "Characters"),
        "Light" => crate::tc!("theme", "Light"),
        other => tl!(other),
    }
}

/// One tab of the strip; `caption` names a contextual tab's tools.
fn strip_tab(
    editor: &mut Editor,
    ui: &mut Ui,
    r: Rect,
    overhang: f32,
    tab: &'static Tab,
    caption: Option<&str>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let font = FontId::proportional(13.0);
    let label = tab_label(tab);
    let resp = ui.interact(
        r,
        ui.scope_id().with(("ribbon_tab", tab.id)),
        Sense::click(),
    );
    if crate::tutorials::is_recording(ui.ctx()) {
        crate::tutorials::record_tab(ui.ctx(), tab.id, r);
    }
    let active = editor.ui.ribbon.tab == tab.id;
    let name = caption.map_or_else(|| label.to_owned(), |c| format!("{c}: {label}"));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, active, &name));
    let tab_radius = egui::CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
    if resp.hovered() {
        ui.painter().rect_filled(r.shrink(2.0), tab_radius, p.hover);
    }
    let color = if active || resp.hovered() {
        p.text
    } else {
        p.text_secondary
    };
    ui.painter().text(
        pos2(r.center().x + overhang * 0.5, r.center().y),
        Align2::CENTER_CENTER,
        label,
        font,
        color,
    );
    crate::widgets::paint_focus_ring(ui, r.shrink(2.0), tab_radius, &resp);
    let resp = crate::widgets::with_pointer(resp, true);
    if active {
        ui.painter().rect_filled(
            Rect::from_center_size(
                pos2(r.center().x, r.max.y - 1.0),
                vec2((r.width() - 16.0).max(12.0), 2.5),
            ),
            egui::CornerRadius::same(1),
            p.accent,
        );
    }
    let resp = if caption.is_some() {
        resp.on_hover_text(&name)
    } else {
        resp
    };
    tab_clicked(editor, ui.input(|i| i.time), tab.id, &resp);
}

/// A click opens the tab and expands the ribbon, never collapses it. Only a
/// double-click on a tab that was already open and expanded collapses it, once.
fn tab_clicked(editor: &mut Editor, now: f64, id: &'static str, resp: &egui::Response) {
    let state = &mut editor.ui.ribbon;
    let just_opened = state
        .tab_opened
        .is_some_and(|(tab, at)| tab == id && now - at < DOUBLE_CLICK_SECS);
    if resp.double_clicked() && !just_opened {
        state.collapsed = !state.collapsed;
        state.tab = id;
        state.tab_opened = None;
    } else if resp.clicked() && !just_opened && (state.tab != id || state.collapsed) {
        state.tab = id;
        state.collapsed = false;
        state.tab_opened = Some((id, now));
    }
}

fn show_tab(
    editor: &mut Editor,
    ui: &mut Ui,
    tab: &'static Tab,
    available: f32,
    metrics: widgets::RibbonMetrics,
    requests: &mut Vec<EditorRequest>,
) {
    let map = editor.ui.story_view;
    let groups = match tab.map_groups {
        Some(map_groups) if map => map_groups,
        _ => tab.groups,
    };
    if groups.is_empty() {
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(tl!(
                "This tab is being built. Its commands are in the menu bar for now."
            ))
            .color(coursecraft_render::palette(ui.ctx()).text_secondary),
        );
        return;
    }
    let blocked = (tab.when == TabWhen::SlideOpen && map).then_some("Open a slide first");
    let visible_groups: Vec<&'static Group> =
        groups.iter().filter(|g| g.has_visible_items()).collect();
    let shrunk = shrunk_groups_for(ui.ctx(), &editor.ui.ribbon, &visible_groups, available);
    let mut pairs: Vec<(&'static Group, bool)> = visible_groups.into_iter().zip(shrunk).collect();
    let rtl = crate::i18n::is_rtl();
    let rtl_width_id = egui::Id::unique(("ribbon_rtl_tab_w", tab.id, crate::i18n::current()));
    let mut rtl_measured_start = None;
    if rtl {
        pairs.reverse();
        let gap = ui.spacing().item_spacing.x;
        let est_total_w: f32 = pairs
            .iter()
            .map(|(group, shrink)| {
                if *shrink {
                    shrunk_group_width(ui.ctx(), group)
                } else {
                    editor
                        .ui
                        .ribbon
                        .group_widths
                        .iter()
                        .find(|(id, _)| *id == group.id)
                        .map_or_else(|| estimate_group_width(ui.ctx(), group), |(_, w)| *w)
                }
            })
            .sum::<f32>()
            + gap * pairs.len() as f32;
        let total_w = ui
            .ctx()
            .data(|d| d.get_temp::<(u64, f32)>(rtl_width_id))
            .filter(|(epoch, _)| *epoch == coursecraft_render::font_epoch(ui.ctx()))
            .map_or(est_total_w, |(_, w)| w);
        let lead = (available - total_w).max(0.0);
        if lead > 0.0 {
            ui.add_space(lead);
        }
        rtl_measured_start = Some(ui.cursor().min.x);
    }
    let mut grew = false;
    for (group, shrink) in pairs {
        if shrink {
            if !editor
                .ui
                .ribbon
                .group_widths
                .iter()
                .any(|(id, _)| *id == group.id)
            {
                let est = estimate_group_width(ui.ctx(), group);
                remember_width(&mut editor.ui.ribbon, group.id, est);
            }
            shrunk_group(editor, ui, group, blocked, metrics, requests);
        } else {
            let prev = editor
                .ui
                .ribbon
                .group_widths
                .iter()
                .find(|(id, _)| *id == group.id)
                .map(|(_, w)| *w);
            let width = show_group(editor, ui, group, blocked, metrics, requests);
            if prev != Some(width) {
                grew = true;
            }
            remember_width(&mut editor.ui.ribbon, group.id, width);
        }
    }
    if let Some(start_x) = rtl_measured_start {
        let actual_w = (ui.cursor().min.x - start_x).max(0.0);
        let epoch = coursecraft_render::font_epoch(ui.ctx());
        let prev = ui.ctx().data(|d| d.get_temp::<(u64, f32)>(rtl_width_id));
        if prev.is_none_or(|(e, w)| e != epoch || (w - actual_w).abs() > 0.5) {
            ui.ctx()
                .data_mut(|d| d.insert_temp(rtl_width_id, (epoch, actual_w)));
            grew = true;
        }
    }
    if grew {
        ui.ctx().request_repaint();
    }
}

/// Width of a group drawn as one button.
const SHRUNK_W: f32 = 64.0;

/// Exact width of a shrunk group button including its trailing separator and spacing.
fn shrunk_group_width(ctx: &egui::Context, group: &'static Group) -> f32 {
    let caption = tl!(group.label);
    let lines = widgets::wrap_label(caption);
    let font = FontId::proportional(11.5);
    let col = egui::Color32::PLACEHOLDER;
    let btn_w = ctx.fonts_mut(|f| {
        let max_w = lines
            .iter()
            .map(|l| {
                f.layout_no_wrap((*l).to_owned(), font.clone(), col)
                    .size()
                    .x
            })
            .fold(0.0_f32, f32::max);
        let line2_w = if lines.len() >= 2 {
            f.layout_no_wrap(lines[1].to_owned(), font.clone(), col)
                .size()
                .x
        } else {
            0.0
        };
        (max_w + 10.0)
            .max(if lines.len() >= 2 {
                line2_w + 28.0
            } else {
                0.0
            })
            .max(44.0)
    });
    // Match `ui.vertical` + `separator` (8 px) + 2 * `item_spacing.x` (2 px each).
    (btn_w + 12.0).max(SHRUNK_W)
}

/// Measure a conservative width estimate for an unmeasured group in the current language.
fn estimate_group_width(ctx: &egui::Context, group: &'static Group) -> f32 {
    let col = egui::Color32::PLACEHOLDER;
    let small_font = FontId::proportional(12.0);
    let large_font = FontId::proportional(11.5);
    let cap_font = FontId::proportional(11.0);
    ctx.fonts_mut(|f| {
        let cap_w = f
            .layout_no_wrap(tl!(group.label).to_owned(), cap_font, col)
            .size()
            .x
            + if group.launcher.is_some() { 22.0 } else { 8.0 };
        let mut total_w = 0.0_f32;
        let visible: Vec<&'static Item> = group.items.iter().filter(|i| !i.is_hidden()).collect();
        let mut rest = visible.as_slice();
        while let Some(first) = rest.first() {
            let kind = run_of(first.kind);
            let len = rest.iter().take_while(|i| run_of(i.kind) == kind).count();
            let (run, tail) = rest.split_at(len);
            rest = tail;
            match kind {
                Run::Large => {
                    for item in run {
                        if let Kind::Gallery { tiles } = item.kind {
                            total_w += (tiles as f32) * 76.0 + 24.0;
                        } else {
                            let lines = widgets::wrap_label(tl!(item.label));
                            let w = lines
                                .iter()
                                .map(|l| {
                                    f.layout_no_wrap((*l).to_owned(), large_font.clone(), col)
                                        .size()
                                        .x
                                })
                                .fold(0.0_f32, f32::max);
                            total_w += (w + 10.0).max(44.0) + 2.0;
                        }
                    }
                }
                Run::Columns => {
                    for col_items in run.chunks(3) {
                        let cw = col_items
                            .iter()
                            .map(|item| {
                                let w = f
                                    .layout_no_wrap(
                                        tl!(item.label).to_owned(),
                                        small_font.clone(),
                                        col,
                                    )
                                    .size()
                                    .x;
                                24.0 + w + 6.0 + if item.kind.is_split() { 18.0 } else { 0.0 }
                            })
                            .fold(0.0_f32, f32::max);
                        total_w += cw + 2.0;
                    }
                }
                Run::Rows => {
                    let rows = if run.len() <= 2 {
                        1
                    } else if run.len() <= 6 {
                        2
                    } else {
                        3
                    };
                    let per_row = run.len().div_ceil(rows);
                    let rw = run
                        .chunks(per_row.max(1))
                        .map(|row| {
                            row.iter()
                                .map(|item| match item.kind {
                                    Kind::Toggle => 24.0,
                                    Kind::ToggleSplit => 42.0,
                                    Kind::Combo { width } | Kind::Number { width } => width,
                                    _ => 24.0,
                                })
                                .sum::<f32>()
                        })
                        .fold(0.0_f32, f32::max);
                    total_w += rw + 2.0;
                }
            }
        }
        total_w.max(cap_w) + 12.0
    })
}

/// Which groups to draw as one button so the rest fit in `available`,
/// rightmost first. Uses measured widths when available and text-measured
/// estimates otherwise, including the real width of each shrunk button.
fn shrunk_groups_for(
    ctx: &egui::Context,
    state: &RibbonState,
    groups: &[&'static Group],
    available: f32,
) -> Vec<bool> {
    let width = |g: &&'static Group| {
        state
            .group_widths
            .iter()
            .find(|(id, _)| *id == g.id)
            .map_or_else(|| estimate_group_width(ctx, g), |(_, w)| *w)
    };
    let mut shrunk = vec![false; groups.len()];
    let gap = 2.0_f32;
    let mut total: f32 = groups.iter().map(width).sum::<f32>() + gap * groups.len() as f32;
    for (i, group) in groups.iter().enumerate().rev() {
        if total <= available {
            break;
        }
        let w = width(group);
        let sw = shrunk_group_width(ctx, group);
        if w > sw {
            shrunk[i] = true;
            total -= w - sw;
        }
    }
    shrunk
}

#[cfg(test)]
fn shrunk_groups(state: &RibbonState, groups: &[&'static Group], available: f32) -> Vec<bool> {
    let width = |g: &&'static Group| {
        state
            .group_widths
            .iter()
            .find(|(id, _)| *id == g.id)
            .map_or(SHRUNK_W, |(_, w)| *w)
    };
    let mut shrunk = vec![false; groups.len()];
    let mut total: f32 = groups.iter().map(width).sum();
    for (i, group) in groups.iter().enumerate().rev() {
        if total <= available {
            break;
        }
        let w = width(group);
        if w > SHRUNK_W {
            shrunk[i] = true;
            total -= w - SHRUNK_W;
        }
    }
    shrunk
}

fn remember_width(state: &mut RibbonState, id: &'static str, width: f32) {
    if !width.is_finite() {
        return;
    }
    match state.group_widths.iter_mut().find(|(g, _)| *g == id) {
        Some(entry) => entry.1 = width,
        None => state.group_widths.push((id, width)),
    }
}

/// A group that doesn't fit: one large button with its caption, opening the
/// whole group in a popup.
fn shrunk_group(
    editor: &mut Editor,
    ui: &mut Ui,
    group: &'static Group,
    blocked: Option<&'static str>,
    metrics: widgets::RibbonMetrics,
    requests: &mut Vec<EditorRequest>,
) {
    let first = group.items.iter().find(|i| !i.is_hidden());
    let icon = first.map_or(Icon::DotsThree, |i| i.icon);
    let paint = first.and_then(icon_painter);
    let caption = tl!(group.label);
    let min_w = (shrunk_group_width(ui.ctx(), group) - 12.0).max(SHRUNK_W - 12.0);
    let inner = ui.vertical(|ui| {
        ui.set_width(min_w);
        let look = (icon, paint);
        let (main, arrow) =
            widgets::large_sized(ui, look, caption, true, true, false, metrics.controls_h);
        if crate::tutorials::is_recording(ui.ctx()) {
            let rect = arrow
                .as_ref()
                .map_or(main.rect, |a| main.rect.union(a.rect));
            crate::tutorials::record_group(ui.ctx(), group.id, rect);
        }
        let main = main.on_hover_text(caption);
        if let Some(arrow) = arrow {
            let arrow = arrow.on_hover_text(caption);
            group_popup(&main, &arrow, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                    show_group(editor, ui, group, blocked, metrics, requests);
                });
            });
        }
    });
    // The colour comes back after the eyedropper closed the group.
    for item in group.items {
        if let Menu::Ui(UiMenu::Own(own)) = item.menu {
            style_menus::take_eyedropper(editor, ui.ctx(), own);
        }
    }
    separator(ui, inner.response.rect);
}

/// The popup of a shrunk group. egui keeps one menu open at a time, so the group remembers its
/// own state: a menu opened from a control inside it doesn't close the group, and a click in
/// that menu (or Escape there) closes only the menu.
fn group_popup(main: &Response, arrow: &Response, content: impl FnOnce(&mut Ui)) {
    let ctx = main.ctx.clone();
    let id = main.id.with("group-popup");
    let was_open = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let menu_was_open = egui::Popup::is_any_open(&ctx);
    let alt_down = (main.has_focus() || arrow.has_focus())
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown));
    let toggled = main.clicked() || arrow.clicked() || alt_down;
    let mut open = was_open != toggled;
    if toggled {
        egui::Popup::close_all(&ctx);
    }
    let shown = egui::Popup::menu(main)
        .id(id.with("area"))
        .anchor(main.rect.union(arrow.rect))
        .open_bool(&mut open)
        .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
        .show(content);
    if let Some(shown) = shown
        && !toggled
    {
        // Escape closes the menu inside first.
        open |= menu_was_open;
        let in_a_menu = ctx
            .pointer_interact_pos()
            .and_then(|at| ctx.layer_id_at(at))
            .is_some_and(|layer| layer.order == egui::Order::Foreground);
        if (shown.response.clicked_elsewhere() && !in_a_menu) || crate::eyedropper::is_active(&ctx)
        {
            open = false;
        }
    }
    ctx.data_mut(|d| d.insert_temp(id, open));
}

fn separator(ui: &mut Ui, r: Rect) {
    let p = coursecraft_render::palette(ui.ctx());
    let x = r.max.x + 4.0;
    ui.painter().line_segment(
        [pos2(x, r.min.y + 4.0), pos2(x, r.max.y - 2.0)],
        egui::Stroke::new(1.0, p.border),
    );
    ui.add_space(8.0);
}

/// How a run of items is laid out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Run {
    Large,
    /// Small buttons in columns of three.
    Columns,
    /// Toggles and combo fields in rows.
    Rows,
}

fn run_of(kind: Kind) -> Run {
    match kind {
        Kind::Large | Kind::LargeSplit => Run::Large,
        Kind::Small | Kind::SmallSplit => Run::Columns,
        Kind::Toggle | Kind::ToggleSplit | Kind::Combo { .. } | Kind::Number { .. } => Run::Rows,
        Kind::Gallery { .. } => Run::Large,
    }
}

/// Draw a group whole; returns the width it took, separator included.
fn show_group(
    editor: &mut Editor,
    ui: &mut Ui,
    group: &'static Group,
    blocked: Option<&'static str>,
    metrics: widgets::RibbonMetrics,
    requests: &mut Vec<EditorRequest>,
) -> f32 {
    let visible_items: Vec<&'static Item> = group
        .items
        .iter()
        .filter(|i| !i.is_hidden() && shown_for_selection(editor, i.action))
        .collect();
    let launcher = group.launcher.filter(|a| !a.is_hidden());
    let p = coursecraft_render::palette(ui.ctx());
    let caption = tl!(group.label);
    let caption_font = FontId::proportional(11.0);
    let caption_w = ui
        .painter()
        .layout_no_wrap(caption.to_owned(), caption_font.clone(), p.text)
        .size()
        .x
        + if launcher.is_some() { 22.0 } else { 8.0 };
    let rtl = crate::i18n::is_rtl();
    let inner = ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
        let controls = ui.horizontal_top(|ui| {
            ui.set_min_height(metrics.controls_h);
            ui.set_min_width(caption_w);
            let mut runs: Vec<(Run, &[&'static Item])> = Vec::new();
            let mut rest = visible_items.as_slice();
            while let Some(first) = rest.first() {
                let kind = run_of(first.kind);
                let len = rest.iter().take_while(|i| run_of(i.kind) == kind).count();
                let (run, tail) = rest.split_at(len);
                rest = tail;
                runs.push((kind, run));
            }
            if rtl {
                runs.reverse();
            }
            for (kind, run) in runs {
                match kind {
                    Run::Large => {
                        if rtl {
                            for item in run.iter().rev() {
                                control(editor, ui, item, blocked, metrics, requests);
                            }
                        } else {
                            for item in run {
                                control(editor, ui, item, blocked, metrics, requests);
                            }
                        }
                    }
                    Run::Columns => {
                        let mut cols: Vec<&[&'static Item]> = run.chunks(3).collect();
                        if rtl {
                            cols.reverse();
                        }
                        for column in cols {
                            if rtl {
                                let col_w = column
                                    .iter()
                                    .map(|item| {
                                        widgets::small_width(
                                            ui,
                                            item_label(item),
                                            item.kind.is_split(),
                                        )
                                    })
                                    .fold(0.0_f32, f32::max);
                                let col_h = (column.len() as f32) * metrics.small_h;
                                ui.allocate_ui_with_layout(
                                    vec2(col_w, col_h.max(metrics.small_h)),
                                    crate::i18n::column_layout(),
                                    |ui| {
                                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                        for item in column {
                                            control(editor, ui, item, blocked, metrics, requests);
                                        }
                                    },
                                );
                            } else {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                    for item in column {
                                        control(editor, ui, item, blocked, metrics, requests);
                                    }
                                });
                            }
                        }
                    }
                    Run::Rows if spec::row_lengths(group.id).is_some() => {
                        let lengths = spec::row_lengths(group.id).unwrap_or(&[]);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = vec2(1.0, 0.0);
                            ui.spacing_mut().interact_size.y = metrics.small_h;
                            let mut left = run;
                            for len in lengths.iter().chain(std::iter::once(&usize::MAX)) {
                                let (row, tail) = left.split_at((*len).min(left.len()));
                                left = tail;
                                if row.is_empty() {
                                    continue;
                                }
                                ui.horizontal(|ui| {
                                    ui.set_height(metrics.small_h);
                                    if rtl {
                                        for item in row.iter().rev() {
                                            control(editor, ui, item, blocked, metrics, requests);
                                        }
                                    } else {
                                        for item in row {
                                            control(editor, ui, item, blocked, metrics, requests);
                                        }
                                    }
                                });
                            }
                        });
                    }
                    Run::Rows => {
                        let rows = if run.len() <= 2 {
                            1
                        } else if run.len() <= 6 {
                            2
                        } else {
                            3
                        };
                        let per_row = run.len().div_ceil(rows);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = vec2(1.0, 0.0);
                            // Three rows fill the control area exactly.
                            ui.spacing_mut().interact_size.y = metrics.small_h;
                            for row in run.chunks(per_row.max(1)) {
                                ui.horizontal(|ui| {
                                    ui.set_height(metrics.small_h);
                                    if rtl {
                                        for item in row.iter().rev() {
                                            control(editor, ui, item, blocked, metrics, requests);
                                        }
                                    } else {
                                        for item in row {
                                            control(editor, ui, item, blocked, metrics, requests);
                                        }
                                    }
                                });
                            }
                        });
                    }
                }
            }
        });
        // Every caption sits on the same line, whatever the controls above it took.
        let width = controls.response.rect.width().max(caption_w);
        let rect = Rect::from_min_size(
            controls.response.rect.min + vec2(0.0, metrics.controls_h),
            vec2(width, metrics.caption_h),
        );
        ui.allocate_rect(rect, Sense::hover());
        let text_rect = if launcher.is_some() {
            if rtl {
                Rect::from_min_max(pos2(rect.min.x + 16.0, rect.min.y), rect.max)
            } else {
                Rect::from_min_max(rect.min, pos2(rect.max.x - 16.0, rect.max.y))
            }
        } else {
            rect
        };
        ui.painter().text(
            text_rect.center(),
            Align2::CENTER_CENTER,
            caption,
            caption_font,
            p.text_secondary,
        );
        if let Some(action) = launcher {
            let lx = if rtl {
                rect.min.x + 8.0
            } else {
                rect.max.x - 8.0
            };
            let r = Rect::from_center_size(pos2(lx, rect.center().y), vec2(14.0, 14.0));
            let name = craft_i18n::fmt(tl!("{group} settings"), &[("group", caption)]);
            let state = availability(editor, action, blocked);
            let resp = widgets::launcher(ui, r, &name, state.is_ok());
            let help_line = launcher_help(action, caption);
            let tip = match &state {
                Ok(()) => format!("{name}\n{help_line}"),
                Err(reason) => format!("{name}\n{reason}"),
            };
            let resp = resp.on_hover_text(&tip);
            if state.is_ok() && resp.clicked() {
                run(editor, action, &resp, requests);
            }
        }
    });
    // Separator between groups.
    let r = inner.response.rect;
    separator(ui, r);
    // `ui.vertical` + `separator`'s `add_space(8.0)` each add `item_spacing.x` (2 px).
    r.width() + 8.0 + 2.0 * ui.spacing().item_spacing.x
}

/// The second line of a ↘ launcher's tooltip: where it opens.
fn launcher_help(action: Action, caption: &str) -> String {
    match action {
        Action::Ui(UiAction::PanelAt(panel, _)) if panel != crate::dock::Panel::Properties => {
            craft_i18n::fmt(
                tl!("Open the {panel} panel."),
                &[("panel", tl!(panel.label()))],
            )
        }
        _ => craft_i18n::fmt(tl!("Open {group} in Properties."), &[("group", caption)]),
    }
}

/// Whether the selection draws this control (contextual controls that only fit some objects,
/// such as the spotlight's hole choices).
fn shown_for_selection(editor: &Editor, action: Action) -> bool {
    match action {
        Action::Ui(UiAction::Context(op)) => contextual::shown(editor, op),
        _ => true,
    }
}

/// The keyboard shortcut of a control, from the command registry or the shell
/// shortcuts, if it has one.
pub(crate) fn shortcut_of(action: Action) -> Option<&'static str> {
    use crate::shortcuts::{ShortcutAction as S, shortcut_for_action, shortcut_for_command};
    let shell = match action {
        Action::Command(id) => {
            return shortcut_for_command(id).or_else(|| {
                coursecraft_engine::registry()
                    .iter()
                    .find(|c| c.id == id)
                    .and_then(|c| c.shortcut)
            });
        }
        Action::Text(spec::TextOp::Bold) => S::Bold,
        Action::Text(spec::TextOp::Italic) => S::Italic,
        Action::Text(spec::TextOp::Underline) => S::Underline,
        Action::Ui(ui) => match ui {
            UiAction::Paste => S::Paste,
            UiAction::Cut => S::Cut,
            UiAction::Copy => S::Copy,
            UiAction::SelectAll => S::SelectAll,
            UiAction::FormatPainter => S::FormatPainter,
            UiAction::NewSlide => return shortcut_for_command("slide.add"),
            UiAction::FindReplace => return shortcut_for_command("course.find"),
            UiAction::Spelling => S::CheckSpelling,
            UiAction::Publish => S::Publish,
            UiAction::Preview => S::PreviewThisSlide,
            UiAction::CourseMap => S::CourseMap,
            UiAction::ZoomFit => S::ZoomFit,
            UiAction::ZoomIn => S::ZoomIn,
            UiAction::ZoomOut => S::ZoomOut,
            UiAction::Shortcuts => S::KeyboardShortcuts,
            UiAction::TextBox => S::InsertTextBox,
            UiAction::Picture => S::InsertPicture,
            _ => return None,
        },
        _ => return None,
    };
    Some(shortcut_for_action(shell))
}

pub(crate) fn tooltip(
    ctx: &egui::Context,
    label: &str,
    shortcut: Option<&str>,
    help: &'static str,
    state: &Result<(), String>,
) -> String {
    let label = &crate::menu::tooltip_with_shortcut(ctx, label, shortcut);
    match state {
        Err(reason) => format!("{label}\n{reason}"),
        Ok(()) if help.is_empty() => label.to_owned(),
        Ok(()) => format!("{label}\n{}", tl!(help)),
    }
}

fn is_menu_only(item: &Item) -> bool {
    matches!(
        item.action,
        Action::Ui(
            UiAction::Arrange
                | UiAction::ApplyLayout
                | UiAction::MorePanels
                | UiAction::Open(_)
                | UiAction::Table
                | UiAction::Shape
                | UiAction::Caption
                | UiAction::Question
                | UiAction::Effect(spec::EffectOp::Options(_) | spec::EffectOp::PathOptions)
                | UiAction::Context(
                    spec::ContextOp::TableMargins
                        | spec::ContextOp::ChartTypeMenu
                        | spec::ContextOp::ChartLegendMenu
                        | spec::ContextOp::ChartNumberFormatMenu
                        | spec::ContextOp::QuestionFeedback
                        | spec::ContextOp::QuestionResults
                        | spec::ContextOp::QuestionScore
                        | spec::ContextOp::QuestionAttempts
                        | spec::ContextOp::SpotlightTargets
                        | spec::ContextOp::SpotlightVeil
                        | spec::ContextOp::SpotlightShape
                        | spec::ContextOp::SpotlightEasing(_)
                        | spec::ContextOp::PictureBrightness
                        | spec::ContextOp::PictureContrast
                        | spec::ContextOp::PictureRecolor
                        | spec::ContextOp::PictureStyles
                        | spec::ContextOp::PictureShape
                        | spec::ContextOp::PictureBorder
                        | spec::ContextOp::PictureEffects
                        | spec::ContextOp::ChangeShape
                        | spec::ContextOp::VideoShowMode
                        | spec::ContextOp::VideoControls
                        | spec::ContextOp::MediaCompression
                        | spec::ContextOp::ExportCaptions
                )
        )
    ) || matches!(
        item.menu,
        Menu::Ui(UiMenu::ShapeEffects | UiMenu::SelectionGroup)
    )
}

/// The drawing that stands for an item's icon when the icon font has none.
fn icon_painter(item: &Item) -> Option<widgets::IconPainter<'static>> {
    (item.id == "slides.translations").then_some(&crate::welcome::paint_globe)
}

pub(crate) fn item_icon(editor: &Editor, item: &Item) -> Icon {
    if matches!(
        item.action,
        Action::Ui(UiAction::Context(spec::ContextOp::MediaVolume))
    ) && let Some(icon) = contextual::media_volume_icon(editor)
    {
        return icon;
    }
    if matches!(
        item.id,
        "paragraph.indent_less"
            | "paragraph.indent_more"
            | "paragraph.reading_direction"
            | "edit.undo"
            | "edit.redo"
    ) {
        return crate::i18n::mirror_icon(item.icon);
    }
    item.icon
}

fn control(
    editor: &mut Editor,
    ui: &mut Ui,
    item: &'static Item,
    blocked: Option<&'static str>,
    metrics: widgets::RibbonMetrics,
    requests: &mut Vec<EditorRequest>,
) {
    if item.is_hidden() {
        return;
    }
    let state = availability(editor, item.action, blocked);
    let enabled = state.is_ok();
    let group_interactive = item.action == Action::Command("group.set_interactive")
        && crate::menu::selected_group_interactive_info(editor)
            .is_some_and(|(_, _, interactive)| interactive);
    let label = if group_interactive {
        tl!("Remove button behaviour")
    } else {
        tl!(item.label)
    };
    let selected = match item.action {
        Action::Command("group.set_interactive") => group_interactive,
        Action::Ui(a) => ui_selected(editor, a),
        Action::Text(op) => text_selected(editor, op),
        _ => false,
    };
    let icon = item_icon(editor, item);
    let mut combo_elided: Option<String> = None;
    let (main, arrow) = match item.kind {
        Kind::Large | Kind::LargeSplit => widgets::large_sized(
            ui,
            (icon, icon_painter(item)),
            label,
            enabled,
            item.kind.is_split(),
            selected,
            metrics.controls_h,
        ),
        Kind::Small | Kind::SmallSplit => {
            let state = (enabled, selected, item.kind.is_split());
            match item.action {
                // Borders shows the set its main part repeats.
                Action::Ui(UiAction::Context(spec::ContextOp::TableBorders)) => {
                    let set = editor.ui.table_pen.last_border.clone();
                    let paint =
                        |painter: &egui::Painter, rect: egui::Rect, color: egui::Color32| {
                            crate::table_border_icons::paint_border_icon(
                                painter,
                                rect,
                                &set,
                                color,
                                color.gamma_multiply(0.35),
                            );
                        };
                    let look = widgets::SmallLook {
                        paint: Some(&paint),
                        bar: None,
                        ..Default::default()
                    };
                    widgets::small_with_height(ui, icon, label, state, look, metrics.small_h)
                }
                // Shading shows the colour its main part applies.
                Action::Ui(UiAction::Context(spec::ContextOp::TableShading)) => {
                    let look = widgets::SmallLook {
                        paint: None,
                        bar: Some(contextual::shading_bar(editor)),
                        ..Default::default()
                    };
                    widgets::small_with_height(ui, icon, label, state, look, metrics.small_h)
                }
                _ => widgets::small_with_height(
                    ui,
                    icon,
                    label,
                    state,
                    widgets::SmallLook::default(),
                    metrics.small_h,
                ),
            }
        }
        Kind::Toggle => {
            let paint = text_icons::of(item.action);
            let paint = paint.as_ref().map(|p| p as widgets::IconPainter<'_>);
            (
                widgets::toggle_with_height(
                    ui,
                    icon,
                    label,
                    enabled,
                    selected,
                    paint,
                    metrics.small_h,
                ),
                None,
            )
        }
        Kind::ToggleSplit => {
            let bar = match item.action {
                Action::Text(spec::TextOp::Color) => Some(font_color_bar(editor)),
                Action::Text(spec::TextOp::Highlight) => Some(highlight_bar(editor)),
                Action::Text(spec::TextOp::Fill) => Some(fill_bar(editor)),
                _ => None,
            };
            let paint = text_icons::of(item.action);
            let look = widgets::SmallLook {
                paint: paint.as_ref().map(|p| p as widgets::IconPainter<'_>),
                bar,
                ..Default::default()
            };
            let (main, arrow) = widgets::toggle_split_bar_height(
                ui,
                icon,
                label,
                enabled,
                selected,
                look,
                metrics.small_h,
            );
            (main, Some(arrow))
        }
        Kind::Combo { width } if item.action == Action::Text(spec::TextOp::Size) => {
            let (field, arrow) = size_field(editor, ui, label, width, enabled);
            (field, Some(arrow))
        }
        Kind::Combo { width } => {
            let value = combo_text(editor, item.action);
            let (resp, elided) = widgets::combo_field_with_elide(ui, label, &value, width, enabled);
            if elided && !value.is_empty() {
                combo_elided = Some(value);
            }
            (resp, None)
        }
        Kind::Number { width } => match item.action {
            Action::Ui(UiAction::Effect(spec::EffectOp::Duration(motion))) => (
                gallery::duration_field(editor, ui, item, motion, width, enabled),
                None,
            ),
            Action::Ui(UiAction::Context(spec::ContextOp::Frame(field))) => (
                contextual::number_field(editor, ui, item, field, width, enabled),
                None,
            ),
            Action::Ui(UiAction::Context(
                op @ (spec::ContextOp::TableRowHeight | spec::ContextOp::TableColumnWidth),
            )) => (
                contextual::table_size_field(editor, ui, item, op, width, enabled),
                None,
            ),
            Action::Ui(UiAction::Context(
                op @ (spec::ContextOp::SpotlightOpacity
                | spec::ContextOp::SpotlightPadding
                | spec::ContextOp::SpotlightDuration(_)),
            )) => (
                contextual::spotlight_field(editor, ui, item, op, width, enabled),
                None,
            ),
            _ => (
                contextual::number_field(editor, ui, item, spec::FrameField::X, width, enabled),
                None,
            ),
        },
        Kind::Gallery { tiles } => {
            let Action::Ui(UiAction::Gallery(g)) = item.action else {
                return;
            };
            let resp = gallery::show(editor, ui, item, g, tiles, &state);
            if crate::tutorials::is_recording(ui.ctx()) {
                crate::tutorials::record_item(ui.ctx(), item.id, resp.rect);
            }
            let tip = tooltip(
                ui.ctx(),
                item_label(item),
                shortcut_of(item.action),
                help::effective_help(item),
                &state,
            );
            resp.on_hover_text(&tip);
            return;
        }
    };
    let tip = tooltip(
        ui.ctx(),
        label,
        shortcut_of(item.action),
        help::effective_help(item),
        &state,
    );
    let tip = match (item.action, editor.automation_port) {
        // Where agents connect, while it runs.
        (Action::Ui(UiAction::Automation), Some(port)) => format!(
            "{tip}\n{}",
            crate::i18n::translate_with(
                "Running on port {port}",
                &[("port", &crate::i18n::ltr(&port.to_string()))],
            )
        ),
        _ => tip,
    };
    let tip = if let Some(value) = combo_elided {
        format!("{value}\n{tip}")
    } else {
        tip
    };
    let main = main.on_hover_text(&tip);
    let arrow = arrow.map(|a| a.on_hover_text(&tip));
    if crate::tutorials::is_recording(ui.ctx()) {
        let rect = arrow
            .as_ref()
            .map_or(main.rect, |a| main.rect.union(a.rect));
        crate::tutorials::record_item(ui.ctx(), item.id, rect);
    }
    if item.can_pin_to_quick_access() {
        attach_quick_access_context_menu(editor, ui, &main, item, enabled);
        if let Some(arrow) = &arrow {
            attach_quick_access_context_menu(editor, ui, arrow, item, enabled);
        }
    }
    // These open their ▾ menu from the whole control.
    let menu_only = is_menu_only(item);
    if enabled && !menu_only && (main.clicked() || main.double_clicked()) {
        // A double click reaches the Format Painter (it keeps it on); other
        // actions run once, on the first click.
        if main.clicked()
            || item.action == Action::Ui(UiAction::FormatPainter)
            || item.action == Action::Ui(UiAction::AnimationPainter)
        {
            run(editor, item.action, &main, requests);
        }
    }
    if item.action == Action::Text(spec::TextOp::Color)
        && let Some(color) = crate::eyedropper::take_pending(
            ui.ctx(),
            &crate::eyedropper::field_key(&TEXT_COLOR_FIELD),
        )
    {
        let hex = crate::properties::color_to_hex(color);
        crate::properties::remember_color(ui.ctx(), &hex);
        apply_text_change(editor, &crate::text_format::Change::Color(hex));
    }
    if let Menu::Ui(UiMenu::Own(own)) = item.menu {
        style_menus::take_eyedropper(editor, ui.ctx(), own);
    }
    if let (Some(arrow), Action::Text(op)) = (&arrow, item.action) {
        widgets::split_popup(&main, arrow, op.main_opens() && enabled)
            .show(|ui| text_menu(editor, ui, op));
    } else if let Some(arrow) = &arrow {
        let shown = widgets::split_popup(&main, arrow, menu_only && enabled).show(|ui| {
            menu(editor, ui, item, blocked, requests);
        });
        if shown.is_none() && item.menu_is(spec::RibbonMenu::TableGrid) {
            table_grid::closed(ui.ctx());
        }
    } else if let Action::Text(op) = item.action
        && op.has_menu()
    {
        // Font, size, colour, spacing: the control itself opens its list.
        widgets::split_popup(&main, &main, enabled).show(|ui| text_menu(editor, ui, op));
    }
}

fn attach_quick_access_context_menu(
    editor: &mut Editor,
    ui: &Ui,
    resp: &egui::Response,
    item: &'static Item,
    enabled: bool,
) {
    let id = item.id;
    let pinned = is_pinned_quick_access(editor, id);
    let at_limit = !pinned && resolved_quick_access(editor).len() >= MAX_QUICK_ACCESS;
    let open_ctx = resp.secondary_clicked()
        || (!enabled && resp.contains_pointer() && ui.input(|i| i.pointer.secondary_clicked()));
    egui::Popup::context_menu(resp)
        .open_memory(open_ctx.then_some(egui::SetOpenCommand::Bool(true)))
        .show(|ui| {
            if pinned {
                if ui.button(tl!("Remove from Quick Access Toolbar")).clicked() {
                    unpin_quick_access(editor, id);
                    ui.close();
                }
            } else {
                let add_btn = ui
                    .add_enabled(
                        !at_limit,
                        egui::Button::new(tl!("Add to Quick Access Toolbar")),
                    )
                    .on_disabled_hover_text(tl!("Quick Access Toolbar is full"));
                if add_btn.clicked() {
                    pin_quick_access(editor, id);
                    ui.close();
                }
            }
        });
}

/// Whether a text toggle is on for the text the controls act on.
fn text_selected(editor: &Editor, op: spec::TextOp) -> bool {
    use coursecraft_course::{Align, ListKind};
    use spec::TextOp;
    let Ok(st) = &editor.ui.ribbon.text else {
        return false;
    };
    match op {
        TextOp::Bold => st.bold == Some(true),
        TextOp::Italic => st.italic == Some(true),
        TextOp::Underline => st.underline == Some(true),
        TextOp::Strikethrough => st.strikethrough == Some(true),
        TextOp::Shadow => st.shadow == Some(true),
        TextOp::Bullets => st.list == Some(ListKind::Bullet),
        TextOp::Numbering => st.list == Some(ListKind::Number),
        TextOp::AlignLeft => st.align == Some(Align::Left),
        TextOp::AlignCenter => st.align == Some(Align::Center),
        TextOp::AlignRight => st.align == Some(Align::Right),
        TextOp::Justify => st.align == Some(Align::Justify),
        TextOp::WrapText => st.wrap == Some(true),
        _ => false,
    }
}

/// The value a combo shows: the font or size at the text, blank when mixed.
pub(crate) fn combo_text(editor: &Editor, action: Action) -> String {
    let Ok(st) = &editor.ui.ribbon.text else {
        return String::new();
    };
    match action {
        Action::Text(spec::TextOp::Font) => st
            .font
            .as_deref()
            .map(|family| crate::font_picker::displayed_font_with_weight(family, st.weight))
            .unwrap_or_default(),
        Action::Text(spec::TextOp::Size) => st
            .size
            .map(|s| editor.ui.prefs.text_unit.format(s))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// A font size being typed on the ribbon, and what it is for.
#[derive(Clone)]
struct SizeDraft {
    text: String,
    original: String,
    selection: crate::Selection,
    /// The object whose text was being edited on the canvas.
    editing: Option<String>,
}

/// Home › Font › Font size: type a size (Enter, Tab or a click elsewhere applies it, Escape
/// leaves it), or pick one from the list.
fn size_field(
    editor: &mut Editor,
    ui: &mut Ui,
    label: &str,
    width: f32,
    enabled: bool,
) -> (egui::Response, egui::Response) {
    let shown = combo_text(editor, Action::Text(spec::TextOp::Size));
    let draft_id = ui.scope_id().with("font-size-draft");
    let draft = ui.data(|d| d.get_temp::<SizeDraft>(draft_id));
    let mut text = draft
        .as_ref()
        .map_or_else(|| shown.clone(), |d| d.text.clone());
    let (field, arrow) = widgets::combo_edit(ui, label, &mut text, width, enabled);
    let editing = |editor: &Editor| editor.ui.inline_edit.as_ref().map(|e| e.object.clone());
    if field.gained_focus()
        && let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), field.id)
    {
        // Typing replaces the size shown.
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(text.chars().count()),
            )));
        state.store(ui.ctx(), field.id);
    }
    if field.has_focus() {
        let draft = SizeDraft {
            text,
            ..draft.unwrap_or_else(|| SizeDraft {
                text: String::new(),
                original: shown,
                selection: editor.selection.clone(),
                editing: editing(editor),
            })
        };
        ui.data_mut(|d| d.insert_temp(draft_id, draft));
        return (field, arrow);
    }
    let Some(draft) = draft else {
        return (field, arrow);
    };
    ui.data_mut(|d| d.remove::<SizeDraft>(draft_id));
    let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
    // A size picked from the list replaces the typed one.
    let on_list = ui
        .input(|i| {
            i.pointer
                .any_down()
                .then(|| i.pointer.interact_pos())
                .flatten()
        })
        .and_then(|pos| ui.ctx().layer_id_at(pos))
        .is_some_and(|layer| layer.order == egui::Order::Foreground);
    if escaped || on_list || text == draft.original || editing(editor) != draft.editing {
        return (field, arrow);
    }
    let Some(px) = editor.ui.prefs.text_unit.parse(&text) else {
        return (field, arrow);
    };
    let px = (px as f32).clamp(1.0, coursecraft_course::MAX_TEXT_SIZE.min(400.0));
    // The click that left the field may have changed the selection: the size is for the
    // objects it was typed for.
    let now = std::mem::replace(&mut editor.selection, draft.selection);
    apply_text_change(editor, &crate::text_format::Change::Size(px));
    editor.selection = now;
    egui::Popup::close_all(ui.ctx());
    (field, arrow)
}

/// The change a text control makes when clicked (controls with a menu make
/// theirs from the menu).
fn text_change(editor: &Editor, op: spec::TextOp) -> Option<crate::text_format::Change> {
    use crate::text_format::Change;
    use coursecraft_course::{Align, ListKind};
    use spec::TextOp;
    Some(match op {
        TextOp::Color => Change::Color(last_font_color(editor)),
        TextOp::Highlight => Change::Highlight(Some(last_highlight(editor))),
        TextOp::Fill => Change::Fill(Some(last_fill(editor))),
        TextOp::Grow => Change::Grow,
        TextOp::Shrink => Change::Shrink,
        TextOp::Bold => Change::Bold,
        TextOp::Italic => Change::Italic,
        TextOp::Underline => Change::Underline,
        TextOp::Strikethrough => Change::Strikethrough,
        TextOp::ClearFormatting => Change::ClearFormatting,
        TextOp::Shadow => Change::Shadow,
        TextOp::Bullets => Change::List(ListKind::Bullet),
        TextOp::Numbering => Change::List(ListKind::Number),
        TextOp::IndentLess => Change::Indent(-1),
        TextOp::IndentMore => Change::Indent(1),
        TextOp::AlignLeft => Change::Align(Align::Left),
        TextOp::AlignCenter => Change::Align(Align::Center),
        TextOp::AlignRight => Change::Align(Align::Right),
        TextOp::Justify => Change::Align(Align::Justify),
        TextOp::WrapText => Change::Wrap,
        TextOp::TextStyles
        | TextOp::Font
        | TextOp::Size
        | TextOp::Spacing
        | TextOp::LineSpacing
        | TextOp::AlignText
        | TextOp::Case
        | TextOp::ReadingDirection
        | TextOp::Direction => return None,
    })
}

/// The colour Font Color applies from its main part: the last one picked from the ribbon, else
/// the theme accent.
fn last_font_color(editor: &Editor) -> String {
    editor
        .ui
        .ribbon
        .last_font_color
        .clone()
        .unwrap_or_else(|| editor.session.course.theme.accent.0.clone())
}

/// The colour Highlight applies from its main part: the last one picked, else yellow.
fn last_highlight(editor: &Editor) -> String {
    editor
        .ui
        .ribbon
        .last_highlight
        .clone()
        .unwrap_or_else(|| HIGHLIGHT_COLORS[0].1.to_owned())
}

/// The colour Text Fill applies from its main part: the last one picked, else the theme accent.
fn last_fill(editor: &Editor) -> String {
    editor
        .ui
        .ribbon
        .last_fill
        .clone()
        .unwrap_or_else(|| editor.session.course.theme.accent.0.clone())
}

/// The bar under the Text Fill icon.
fn fill_bar(editor: &Editor) -> egui::Color32 {
    coursecraft_render::parse_color(&coursecraft_course::Color(last_fill(editor)))
        .unwrap_or(egui::Color32::GRAY)
}

/// The bar under the Font Color icon.
fn font_color_bar(editor: &Editor) -> egui::Color32 {
    coursecraft_render::parse_color(&coursecraft_course::Color(last_font_color(editor)))
        .unwrap_or(egui::Color32::GRAY)
}

/// The bar under the Highlight icon.
fn highlight_bar(editor: &Editor) -> egui::Color32 {
    coursecraft_render::parse_color(&coursecraft_course::Color(last_highlight(editor)))
        .unwrap_or(egui::Color32::YELLOW)
}

/// Apply a text change from the ribbon, remembering a picked Font Color or Highlight colour so the
/// main part of that control applies it next time.
fn apply_text_change(editor: &mut Editor, change: &crate::text_format::Change) -> bool {
    use crate::text_format::Change;
    match change {
        Change::Color(hex) => editor.ui.ribbon.last_font_color = Some(hex.clone()),
        Change::Highlight(Some(hex)) => editor.ui.ribbon.last_highlight = Some(hex.clone()),
        Change::Fill(Some(hex)) => editor.ui.ribbon.last_fill = Some(hex.clone()),
        _ => {}
    }
    crate::text_format::apply(editor, change)
}

/// The eyedropper's name for the ribbon's Font Color.
const TEXT_COLOR_FIELD: &str = "ribbon_text_color";

/// The ▾ list of a text control; a pick applies at once.
fn text_menu(editor: &mut Editor, ui: &mut Ui, op: spec::TextOp) {
    use crate::text_format::{Change, LINE_SPACINGS, SPACINGS};
    use coursecraft_course::VAlign;
    use spec::TextOp;
    let st = editor.ui.ribbon.text.clone().unwrap_or_default();
    let unit = editor.ui.prefs.text_unit;
    let mut picked: Option<Change> = None;
    let mut weighted_system_font = false;
    let mut item = |ui: &mut Ui, label: &str, on: bool, change: Change| {
        if ui.add(egui::Button::selectable(on, label)).clicked() {
            picked = Some(change);
        }
    };
    match op {
        TextOp::TextStyles => {
            text_styles_menu(editor, ui);
            return;
        }
        TextOp::Font => {
            // The inspector's font picker list: search, the course's fonts,
            // recent and installed fonts, Add font….
            use crate::font_picker::FontPickerAction;
            let shown = st
                .font
                .as_deref()
                .map(crate::font_picker::displayed_font)
                .unwrap_or_default();
            let mut requests = Vec::new();
            let state = &mut editor.ui;
            let action = crate::font_picker::show_font_list(
                ui,
                "ribbon_font",
                &shown,
                st.weight,
                &state.properties_lists.font_families,
                &mut state.properties.recent_fonts,
                state.system_fonts.as_deref(),
                &mut state.properties.system_fonts_list_requested,
                &mut state.properties.system_font_search,
                &mut requests,
            );
            let font_change = |family: String, weight| match weight {
                Some(w) => Change::FontWithWeight(family, w),
                None => Change::Font(family),
            };
            match action {
                Some(FontPickerAction::PickCourseOrRecent { family, weight }) => {
                    picked = Some(font_change(family, weight));
                }
                Some(FontPickerAction::PickSystem { family, weight }) => {
                    if weight.is_some() {
                        weighted_system_font = true;
                    } else {
                        requests.push(EditorRequest::AddSystemFont {
                            family: family.clone(),
                            apply: None,
                        });
                    }
                    picked = Some(font_change(family, weight));
                }
                Some(FontPickerAction::AddFont) => requests.push(EditorRequest::PickFonts),
                None => {}
            }
            editor.pending_requests.append(&mut requests);
        }
        TextOp::Size => {
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    for size in unit.presets() {
                        let on = st.size.is_some_and(|s| (s - size).abs() < 0.05);
                        item(ui, &unit.format(size), on, Change::Size(size));
                    }
                });
        }
        TextOp::Spacing => {
            for (label, points) in SPACINGS {
                let on = st.letter_spacing.is_some_and(|v| (v - points).abs() < 0.01);
                item(ui, tl!(label), on, Change::Spacing(points));
            }
        }
        TextOp::LineSpacing => {
            for lines in LINE_SPACINGS {
                let on = st.line_height.is_none()
                    && st.line_spacing.is_some_and(|l| (l - lines).abs() < 0.01);
                item(
                    ui,
                    format!("{lines:.2}")
                        .trim_end_matches('0')
                        .trim_end_matches('.'),
                    on,
                    Change::LineSpacing(lines),
                );
            }
            line_height_menu(editor, ui, &st, &mut picked);
        }
        TextOp::AlignText => {
            for (label, valign) in [
                ("Top", VAlign::Top),
                ("Middle", VAlign::Middle),
                ("Bottom", VAlign::Bottom),
            ] {
                item(
                    ui,
                    tl!(label),
                    st.valign == Some(valign),
                    Change::VAlign(valign),
                );
            }
        }
        TextOp::Case => {
            use coursecraft_course::CaseChange;
            for (label, case) in [
                ("Sentence case", CaseChange::Sentence),
                ("lowercase", CaseChange::Lower),
                ("UPPERCASE", CaseChange::Upper),
                ("Capitalise Each Word", CaseChange::Title),
                ("tOGGLE cASE", CaseChange::Toggle),
            ] {
                item(ui, tl!(label), false, Change::Case(case));
            }
        }
        TextOp::Highlight => {
            highlight_menu(editor, ui, &mut picked);
        }
        TextOp::Fill => {
            fill_menu(editor, ui, &mut picked);
        }
        TextOp::Direction => {
            use coursecraft_course::TextDirection;
            for (label, direction) in [
                ("Horizontal", TextDirection::Horizontal),
                ("Rotate all text 90°", TextDirection::Vertical),
                ("Rotate all text 270°", TextDirection::Vertical270),
                ("Stacked", TextDirection::Stacked),
            ] {
                item(
                    ui,
                    tl!(label),
                    st.direction == Some(direction),
                    Change::Direction(direction),
                );
            }
        }
        TextOp::ReadingDirection => {
            use coursecraft_course::ParagraphDirection;
            for dir in ParagraphDirection::ALL {
                item(
                    ui,
                    tl!(dir.label()),
                    st.reading_direction == Some(dir),
                    Change::ParagraphDirection(dir),
                );
            }
        }
        TextOp::Bullets => {
            bullets_menu(editor, ui, &st, &mut picked);
        }
        TextOp::Numbering => {
            numbering_menu(editor, ui, &st, &mut picked);
        }
        TextOp::Color => {
            // The inspector's colour picker: eyedropper, palette, theme and
            // recent swatches, the colour wheel.
            let pending_id = egui::Id::unique("ribbon_text_color_pending");
            let (mut hex, mut pending) = ui
                .ctx()
                .data(|d| d.get_temp::<(String, bool)>(pending_id))
                .filter(|(_, pending)| *pending)
                .unwrap_or_else(|| (st.color.clone().unwrap_or_default(), false));
            let parsed =
                coursecraft_render::parse_color(&coursecraft_course::Color(hex.trim().to_owned()));
            let swatch = crate::properties::color_picker_body(
                ui,
                &mut hex,
                parsed,
                pending_id,
                &crate::eyedropper::field_key(&TEXT_COLOR_FIELD),
                &mut pending,
            );
            if swatch {
                picked = Some(Change::Color(hex.clone()));
                pending = false;
            } else if pending && !ui.input(|i| i.pointer.any_down()) {
                // A drag across the wheel is one change, applied on release;
                // the popup stays open for another try.
                crate::properties::remember_color(ui.ctx(), &hex);
                apply_text_change(editor, &Change::Color(hex.clone()));
                pending = false;
            }
            ui.ctx()
                .data_mut(|d| d.insert_temp(pending_id, (hex.clone(), pending)));
            if swatch {
                crate::properties::remember_color(ui.ctx(), &hex);
            }
        }
        _ => {}
    }
    if let Some(change) = picked {
        if weighted_system_font {
            crate::text_format::apply_with_font_source(editor, &change, true);
        } else {
            apply_text_change(editor, &change);
        }
        ui.close();
    }
}

/// The standard highlight colours: name and hex.
pub(crate) const HIGHLIGHT_COLORS: [(&str, &str); 8] = [
    ("Yellow", "#FFFF00"),
    ("Bright Green", "#00FF00"),
    ("Turquoise", "#00FFFF"),
    ("Pink", "#FF00FF"),
    ("Blue", "#0070FF"),
    ("Red", "#FF0000"),
    ("Orange", "#FFA500"),
    ("Light Grey", "#D9D9D9"),
];

/// Highlight ▾: the theme colours, a few standard highlight colours and No Color.
fn highlight_menu(editor: &Editor, ui: &mut Ui, picked: &mut Option<crate::text_format::Change>) {
    let theme = &editor.session.course.theme;
    if let Some(hex) = crate::properties::swatch_row(
        ui,
        "Theme colours",
        &crate::properties::theme_swatches(theme),
    ) {
        *picked = Some(crate::text_format::Change::Highlight(Some(hex)));
    }
    if let Some(hex) =
        crate::properties::swatch_row(ui, "Palette", &crate::properties::palette_swatches(theme))
    {
        *picked = Some(crate::text_format::Change::Highlight(Some(hex)));
    }
    let standard: Vec<(String, String)> = HIGHLIGHT_COLORS
        .iter()
        .map(|(name, hex)| (tl!(*name).to_owned(), (*hex).to_owned()))
        .collect();
    if let Some(hex) = crate::properties::swatch_row(ui, "Highlight colours", &standard) {
        *picked = Some(crate::text_format::Change::Highlight(Some(hex)));
    }
    if ui.button(tl!("No Colour")).clicked() {
        *picked = Some(crate::text_format::Change::Highlight(None));
    }
}

/// Text Fill ▾: the theme colours, the palette, white and black, and No Fill.
fn fill_menu(editor: &Editor, ui: &mut Ui, picked: &mut Option<crate::text_format::Change>) {
    use crate::text_format::Change;
    let theme = &editor.session.course.theme;
    if let Some(hex) = crate::properties::swatch_row(
        ui,
        "Theme colours",
        &crate::properties::theme_swatches(theme),
    ) {
        *picked = Some(Change::Fill(Some(hex)));
    }
    if let Some(hex) =
        crate::properties::swatch_row(ui, "Palette", &crate::properties::palette_swatches(theme))
    {
        *picked = Some(Change::Fill(Some(hex)));
    }
    let standard: Vec<(String, String)> = [("White", "#FFFFFF"), ("Black", "#000000")]
        .iter()
        .map(|(name, hex)| (crate::tc!("colour", *name).to_owned(), (*hex).to_owned()))
        .collect();
    if let Some(hex) = crate::properties::swatch_row(ui, "Standard colours", &standard) {
        *picked = Some(Change::Fill(Some(hex)));
    }
    if ui.button(tl!("No Fill")).clicked() {
        *picked = Some(Change::Fill(None));
    }
}

/// The numbering schemes, in the order the menu and the window list them.
pub(crate) const NUMBER_SCHEMES: [coursecraft_course::NumberScheme; 16] =
    coursecraft_course::NumberScheme::ALL;

/// A scheme's sample text (`1. 2. 3.`), also its name in the window.
pub(crate) fn scheme_sample(scheme: coursecraft_course::NumberScheme) -> String {
    use coursecraft_course::NumberScheme as N;
    match scheme {
        N::ArabicPeriod => "1. 2. 3.",
        N::ArabicParenR => "1) 2) 3)",
        N::ArabicParenBoth => "(1) (2) (3)",
        N::ArabicPlain => "1 2 3",
        N::AlphaLcPeriod => "a. b. c.",
        N::AlphaLcParenR => "a) b) c)",
        N::AlphaLcParenBoth => "(a) (b) (c)",
        N::AlphaUcPeriod => "A. B. C.",
        N::AlphaUcParenR => "A) B) C)",
        N::AlphaUcParenBoth => "(A) (B) (C)",
        N::RomanLcPeriod => "i. ii. iii.",
        N::RomanLcParenR => "i) ii) iii)",
        N::RomanLcParenBoth => "(i) (ii) (iii)",
        N::RomanUcPeriod => "I. II. III.",
        N::RomanUcParenR => "I) II) III)",
        N::RomanUcParenBoth => "(I) (II) (III)",
    }
    .to_owned()
}

/// The Start at change, only when the number was edited (`N100`).
pub(crate) fn start_at_change(edited: bool, value: u32) -> Option<crate::text_format::Change> {
    edited.then_some(crate::text_format::Change::StartAt(value))
}

/// Bullets ▾: None, the ready bullet styles, recently used ones, and the window.
fn bullets_menu(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    st: &crate::text_format::TextState,
    picked: &mut Option<crate::text_format::Change>,
) {
    use crate::bullets_dialog::{BulletChoice, bullet_gallery, choice_fields, ready_choices};
    let on = st.list == Some(coursecraft_course::ListKind::Bullet);
    if ui
        .add(egui::Button::selectable(
            st.list == Some(coursecraft_course::ListKind::None),
            tl!("None"),
        ))
        .clicked()
    {
        *picked = Some(crate::text_format::Change::Bullets(
            serde_json::json!({ "list": "none" }),
        ));
    }
    let current = st.first_paragraph.as_ref().filter(|_| on).and_then(|p| {
        match (&p.bullet_icon, &p.bullet) {
            (Some(icon), _) => Some(BulletChoice::Icon(icon.clone())),
            (None, Some(glyph)) => Some(BulletChoice::Glyph(glyph.clone())),
            (None, None) => None,
        }
    });
    ui.add_space(coursecraft_render::SPACE_SM);
    if let Some(choice) = bullet_gallery(ui, current.as_ref(), &ready_choices()) {
        editor.ui.insert_text.bullets.note_recent(choice.clone());
        *picked = Some(crate::text_format::Change::Bullets(choice_fields(&choice)));
    }
    let recent = editor.ui.insert_text.bullets.recent.clone();
    if !recent.is_empty() {
        ui.add_space(coursecraft_render::SPACE_SM);
        ui.label(egui::RichText::new(tl!("Recently used")).small().weak());
        if let Some(choice) = bullet_gallery(ui, current.as_ref(), &recent) {
            *picked = Some(crate::text_format::Change::Bullets(choice_fields(&choice)));
        }
    }
    ui.separator();
    if ui.button(tl!("Bullets and Numbering…")).clicked() {
        crate::bullets_dialog::open(editor);
        ui.close();
    }
}

/// Numbering ▾: the sixteen schemes with samples, Start at…, and the window.
fn numbering_menu(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    st: &crate::text_format::TextState,
    picked: &mut Option<crate::text_format::Change>,
) {
    use coursecraft_course::NumberScheme as N;
    for scheme in NUMBER_SCHEMES {
        match scheme {
            N::ArabicPeriod => widgets::menu_heading(ui, tl!("Numbers")),
            N::AlphaLcPeriod => widgets::menu_heading(ui, tl!("Letters")),
            N::RomanLcPeriod => widgets::menu_heading(ui, tl!("Roman numerals")),
            _ => {}
        }
        let on = st.number_scheme == Some(scheme);
        if ui
            .add(egui::Button::selectable(on, scheme_sample(scheme)))
            .clicked()
        {
            *picked = Some(crate::text_format::Change::NumberScheme(scheme));
        }
    }
    ui.separator();
    let id = egui::Id::unique("ribbon_numbering_start_at");
    let pass = ui.ctx().cumulative_pass_nr();
    // The number only counts once it was edited: clicking in and away must not turn the
    // text into a numbered list (`N100`). Entries older than the previous pass came from
    // a popup closed by Escape and are discarded.
    let edited_before = ui
        .ctx()
        .data(|d| d.get_temp::<(u32, u64)>(id))
        .filter(|(_, saved_pass)| saved_pass.saturating_add(1) >= pass)
        .map(|(v, _)| v);
    if edited_before.is_none() {
        ui.ctx().data_mut(|d| d.remove::<(u32, u64)>(id));
    }
    let original = st.start_at.unwrap_or(1);
    let mut value: u32 = edited_before.unwrap_or(original);
    ui.horizontal(|ui| {
        ui.label(tl!("Start at"));
        let resp = ui.add(
            egui::DragValue::new(&mut value)
                .range(1..=99_999)
                .speed(0.2),
        );
        let phase = crate::drag_preview::track_drag_value(ui, &resp, &mut value, original);
        match phase {
            crate::drag_preview::DragPhase::Preview => {
                if resp.changed() || edited_before.is_some() {
                    ui.ctx().data_mut(|d| d.insert_temp(id, (value, pass)));
                    if st.list == Some(coursecraft_course::ListKind::Number) && value == original {
                        crate::drag_preview::clear_preview_for(ui.ctx(), resp.id);
                    } else {
                        submit_ribbon_paragraphs_preview(
                            editor,
                            ui.ctx(),
                            resp.id,
                            serde_json::json!({
                                "list": "number",
                                "start_at": value,
                            }),
                        );
                    }
                } else {
                    crate::drag_preview::clear_preview_for(ui.ctx(), resp.id);
                }
            }
            crate::drag_preview::DragPhase::Commit => {
                ui.ctx().data_mut(|d| d.remove::<(u32, u64)>(id));
                if let Some(change) =
                    start_at_change(edited_before.is_some() || resp.changed(), value)
                {
                    *picked = Some(change);
                }
            }
            crate::drag_preview::DragPhase::Cancelled => {
                ui.ctx().data_mut(|d| d.remove::<(u32, u64)>(id));
            }
            crate::drag_preview::DragPhase::Idle => {
                if !resp.has_focus() && !resp.dragged() {
                    ui.ctx().data_mut(|d| d.remove::<(u32, u64)>(id));
                }
            }
        }
    });
    ui.separator();
    if ui.button(tl!("Bullets and Numbering…")).clicked() {
        crate::bullets_dialog::open(editor);
        ui.close();
    }
}

/// Line Spacing ▾ below the multiples: Exactly… and At least…, a height in slide
/// pixels that applies once it was edited.
fn line_height_menu(
    editor: &Editor,
    ui: &mut Ui,
    st: &crate::text_format::TextState,
    picked: &mut Option<crate::text_format::Change>,
) {
    use coursecraft_course::LineHeight;
    ui.separator();
    let natural = (st.size.unwrap_or(20.0) * 1.2)
        .round()
        .clamp(1.0, LineHeight::MAX);
    let pass = ui.ctx().cumulative_pass_nr();
    for (label, exact) in [("Exactly", true), ("At least", false)] {
        let id = egui::Id::unique(("ribbon_line_height", exact));
        let current = st
            .line_height
            .filter(|h| matches!(h, LineHeight::Exactly(_)) == exact);
        let edited_before = ui
            .ctx()
            .data(|d| d.get_temp::<(f32, u64)>(id))
            .filter(|(_, saved_pass)| saved_pass.saturating_add(1) >= pass)
            .map(|(v, _)| v);
        if edited_before.is_none() {
            ui.ctx().data_mut(|d| d.remove::<(f32, u64)>(id));
        }
        let original = current.map(LineHeight::px).unwrap_or(natural);
        let mut value = edited_before.unwrap_or(original);
        ui.horizontal(|ui| {
            // The kind in use reads strong.
            let text = if label == "Normal" {
                egui::RichText::new(crate::tc!("spacing", "Normal"))
            } else {
                egui::RichText::new(tl!(label))
            };
            ui.label(if current.is_some() {
                text.strong()
            } else {
                text
            });
            let resp = ui.add(
                egui::DragValue::new(&mut value)
                    .range(1.0..=LineHeight::MAX)
                    .speed(0.5)
                    .suffix(" px"),
            );
            let phase = crate::drag_preview::track_drag_value(ui, &resp, &mut value, original);
            let make_height = |v: f32| {
                if exact {
                    LineHeight::Exactly(v)
                } else {
                    LineHeight::AtLeast(v)
                }
            };
            match phase {
                crate::drag_preview::DragPhase::Preview => {
                    if (resp.changed() || edited_before.is_some()) && value.is_finite() {
                        ui.ctx().data_mut(|d| d.insert_temp(id, (value, pass)));
                        if current.is_some_and(|h| (h.px() - value).abs() <= 1e-3) {
                            crate::drag_preview::clear_preview_for(ui.ctx(), resp.id);
                        } else {
                            submit_ribbon_paragraphs_preview(
                                editor,
                                ui.ctx(),
                                resp.id,
                                serde_json::json!({ "line_height": make_height(value) }),
                            );
                        }
                    } else {
                        crate::drag_preview::clear_preview_for(ui.ctx(), resp.id);
                    }
                }
                crate::drag_preview::DragPhase::Commit => {
                    ui.ctx().data_mut(|d| d.remove::<(f32, u64)>(id));
                    if (edited_before.is_some() || resp.changed()) && value.is_finite() {
                        *picked = Some(crate::text_format::Change::LineHeight(make_height(value)));
                    }
                }
                crate::drag_preview::DragPhase::Cancelled => {
                    ui.ctx().data_mut(|d| d.remove::<(f32, u64)>(id));
                }
                crate::drag_preview::DragPhase::Idle => {
                    if !resp.has_focus() && !resp.dragged() {
                        ui.ctx().data_mut(|d| d.remove::<(f32, u64)>(id));
                    }
                }
            }
        });
    }
}

fn submit_ribbon_paragraphs_preview(
    editor: &Editor,
    ctx: &egui::Context,
    widget_id: egui::Id,
    fields: serde_json::Value,
) {
    let slide_id = &editor.selection.slide;
    let Some(slide) = editor.session.course.slide(slide_id) else {
        return;
    };
    let Some(obj_map) = fields.as_object() else {
        return;
    };
    let mut cmds = Vec::new();
    for obj_id in editor
        .selection
        .object
        .iter()
        .chain(editor.selection.also.iter())
    {
        let supports_paragraphs = slide.object(obj_id).is_some_and(|(o, _)| {
            matches!(
                o.kind,
                coursecraft_course::ObjectKind::Text { .. }
                    | coursecraft_course::ObjectKind::Shape { text: Some(_), .. }
            )
        });
        if supports_paragraphs {
            let mut params = serde_json::json!({
                "slide": slide_id,
                "object": obj_id,
            });
            if let (Some(edit), Some((sel_slide, sel_obj, sel_range, sel_cursor))) = (
                editor.ui.inline_edit.as_ref(),
                editor.ui.inline_edit_selection.as_ref(),
            ) && edit.slide == *slide_id
                && edit.object == *obj_id
                && edit.extra_id.is_none()
                && edit.cell.is_none()
                && sel_slide == slide_id
                && sel_obj == obj_id
            {
                let (s, e) = sel_range.unwrap_or((*sel_cursor, *sel_cursor));
                let (para_start, para_end) =
                    coursecraft_course::text::paragraph_range_at(&edit.buffer, s, e);
                params["start"] = serde_json::json!(para_start);
                params["end"] = serde_json::json!(para_end);
            }
            if let Some(dst) = params.as_object_mut() {
                for (k, v) in obj_map {
                    dst.insert(k.clone(), v.clone());
                }
            }
            cmds.push(("text.set_paragraphs", params));
        }
    }
    if cmds.is_empty() {
        crate::drag_preview::clear_preview_for(ctx, widget_id);
    } else {
        crate::drag_preview::submit_preview(ctx, widget_id, slide_id, cmds);
    }
}

/// Menu entries that mark themselves as the default choice of their menu.
pub(crate) fn is_default_entry(id: &str) -> bool {
    id == "paste.destination"
}

pub(crate) fn menu(
    editor: &mut Editor,
    ui: &mut Ui,
    item: &'static Item,
    blocked: Option<&'static str>,
    requests: &mut Vec<EditorRequest>,
) {
    match item.menu {
        Menu::None => {}
        Menu::Items(entries) => {
            for entry in entries.iter().filter(|e| !e.is_hidden()) {
                let state = availability(editor, entry.action, blocked);
                let label = tl!(entry.label);
                if entry.kind.is_split() {
                    // An entry with a menu of its own, such as the callout shapes.
                    ui.add_enabled_ui(state.is_ok(), |ui| {
                        ui.menu_button(label, |ui| menu(editor, ui, entry, blocked, requests));
                    });
                    continue;
                }
                let mut button = egui::Button::new(label);
                if is_default_entry(entry.id) {
                    // The entry the main button (and Ctrl+V) uses.
                    button = button.shortcut_text(tl!("Default"));
                }
                let item_tip = tooltip(
                    ui.ctx(),
                    label,
                    shortcut_of(entry.action),
                    help::effective_help(entry),
                    &state,
                );
                let resp = ui.add_enabled(state.is_ok(), button);
                let resp = if state.is_ok() {
                    resp.on_hover_text(&item_tip)
                } else {
                    resp.on_disabled_hover_text(&item_tip)
                };
                if resp.clicked() {
                    run(editor, entry.action, &resp, requests);
                    ui.close();
                }
            }
        }
        Menu::Ui(UiMenu::NewSlide) => crate::slides::show_new_slide_popup(ui, editor),
        Menu::Ui(UiMenu::ApplyLayout) => crate::slides::show_apply_layout_menu(ui, editor),
        Menu::Ui(UiMenu::Preview) => crate::menu::show_preview_menu_items(editor, ui, requests),
        Menu::Ui(UiMenu::Shapes) => shapes_menu_category(editor, ui, None),
        Menu::Ui(UiMenu::Callouts) => shapes_menu_category(
            editor,
            ui,
            Some(coursecraft_course::ShapeCategory::Callouts),
        ),
        Menu::Ui(UiMenu::Questions) => crate::new_slide_menu::question_menu(editor, ui),
        Menu::Ui(UiMenu::QuestionFeedback) => contextual::question_feedback_menu(editor, ui),
        Menu::Ui(UiMenu::QuestionResults) => contextual::question_results_menu(editor, ui),
        Menu::Ui(UiMenu::QuestionScore) => contextual::question_score_menu(editor, ui),
        Menu::Ui(UiMenu::QuestionAttempts) => contextual::question_attempts_menu(editor, ui),
        Menu::Ui(UiMenu::EffectOptions(motion)) => {
            gallery::effect_options_menu(editor, ui, motion);
        }
        Menu::Ui(UiMenu::MotionPresets) => motion_presets::menu(editor, ui),
        Menu::Ui(UiMenu::PathOptions) => path_options::menu(editor, ui),
        Menu::Ui(UiMenu::TableShading) => contextual::shading_menu(editor, ui),
        Menu::Ui(UiMenu::TableBorders) => contextual::borders_menu(editor, ui),
        Menu::Ui(UiMenu::TableMargins) => contextual::margins_menu(editor, ui),
        Menu::Ui(UiMenu::SpotlightTargets) => contextual::spotlight_targets_menu(editor, ui),
        Menu::Ui(UiMenu::SpotlightVeil) => contextual::spotlight_veil_menu(editor, ui),
        Menu::Ui(UiMenu::SpotlightShapes) => contextual::spotlight_shapes_menu(editor, ui),
        Menu::Ui(UiMenu::SpotlightEasing(motion)) => {
            contextual::spotlight_easing_menu(editor, ui, motion);
        }
        Menu::Ui(UiMenu::PictureBrightness) => crate::picture_style::brightness_menu(editor, ui),
        Menu::Ui(UiMenu::PictureContrast) => crate::picture_style::contrast_menu(editor, ui),
        Menu::Ui(UiMenu::PictureRecolor) => crate::picture_style::recolor_menu(editor, ui),
        Menu::Ui(UiMenu::PictureStyles) => crate::picture_gallery::styles_menu(editor, ui),
        Menu::Ui(UiMenu::PictureShape) => crate::picture_style::shape_menu(editor, ui),
        Menu::Ui(UiMenu::PictureBorder) => crate::picture_style::border_menu(editor, ui),
        Menu::Ui(UiMenu::ChangeShape) => contextual::change_shape_menu(editor, ui),
        Menu::Ui(UiMenu::VideoShowMode) => contextual::video_show_mode_menu(editor, ui),
        Menu::Ui(UiMenu::VideoControls) => contextual::video_controls_menu(editor, ui),
        Menu::Ui(UiMenu::MediaVolume) => contextual::media_volume_menu(editor, ui),
        Menu::Ui(UiMenu::MediaCompression) => contextual::media_compression_menu(editor, ui),
        Menu::Ui(UiMenu::ExportCaptions) => contextual::export_captions_menu(editor, ui),
        Menu::Ui(UiMenu::PictureEffects) => crate::picture_style::effects_menu(editor, ui),
        Menu::Ui(UiMenu::ShapeEffects) => crate::shape_effects::effects_menu(editor, ui),
        Menu::Ui(UiMenu::Own(own)) => style_menus::show(editor, ui, own),
        Menu::Ui(UiMenu::SelectionGroup) => crate::selection_group::menu(editor, ui),
        Menu::Ui(UiMenu::ThemeFonts) => crate::theme_dialog::theme_fonts_menu(editor, ui),
        Menu::Ui(UiMenu::Panels) => more_panels_menu(editor, ui),
        Menu::Ui(UiMenu::Arrange) => {
            let mut action = None;
            crate::menu::arrange_menu_items(editor, ui, &mut action, requests);
            if let Some((id, params)) = action {
                editor.run(id, params);
            }
        }
    }
}

/// More panels ▾: every panel under its family heading, a check mark on the open ones.
/// Docked panels need Docked Panels; Tools panels float when docking is off.
fn more_panels_menu(editor: &mut Editor, ui: &mut Ui) {
    let docked = editor.ui.dock.enabled;
    for family in crate::panels::Family::ALL {
        ui.label(egui::RichText::new(tl!(family.label())).weak().small());
        for panel in crate::dock::Panel::ALL {
            if panel == crate::dock::Panel::Canvas || crate::panels::family(panel) != family {
                continue;
            }
            let mut open = crate::panels::is_shown(editor, panel);
            let usable = docked
                || family.floats_undocked()
                || matches!(
                    panel,
                    crate::dock::Panel::Comments | crate::dock::Panel::Phone
                );
            let resp = crate::widgets::checkbox_enabled(
                ui,
                usable,
                &mut open,
                tl!(panel.label()),
                tl!("Turn on Docked Panels first"),
            );
            if resp.changed() {
                toggle_panel(editor, panel);
                ui.close();
            }
        }
    }
}

/// Shape ▾ / Caption ▾: the shape gallery, optionally filtered to one category.
fn shapes_menu_category(
    editor: &mut Editor,
    ui: &mut Ui,
    category: Option<coursecraft_course::ShapeCategory>,
) {
    let mut picked = None;
    let output = match category {
        Some(cat) => crate::shape_gallery::show_shape_gallery_category(
            ui,
            &mut editor.ui.shape_gallery_query,
            cat,
            &mut |pick| picked = Some(pick),
        ),
        None => crate::shape_gallery::show_shape_gallery(
            ui,
            &mut editor.ui.shape_gallery_query,
            &mut |pick| picked = Some(pick),
        ),
    };
    editor.ui.shape_gallery_rects = output.icons;
    editor.ui.shape_gallery_draw_rects = output.draw_icons;
    editor.ui.shape_gallery_search_rect = output.search_rect;
    match picked {
        Some(crate::shape_gallery::GalleryPick::Shape(kind)) => {
            crate::toolbar::insert_shape(editor, kind);
            ui.close();
        }
        Some(crate::shape_gallery::GalleryPick::Draw(tool)) => {
            crate::toolbar::insert_draw(editor, tool);
            ui.close();
        }
        None => {}
    }
}

/// The first "Style N" that no text style uses yet.
pub(crate) fn free_style_name(styles: &[coursecraft_course::NamedTextStyle]) -> String {
    (1..)
        .map(|n| format!("Style {n}"))
        .find(|name| !styles.iter().any(|s| s.name == *name))
        .unwrap_or_else(|| "Style".to_owned())
}

/// Text Styles ▾: apply a course style to the selected text boxes, make one
/// from the first, or manage them.
fn text_styles_menu(editor: &mut Editor, ui: &mut Ui) {
    let Ok(targets) = crate::text_format::targets(editor) else {
        return;
    };
    let course = &editor.session.course;
    let slide = targets.first().map(|t| t.slide.clone()).unwrap_or_default();
    // Named styles link to text boxes only, not to shapes or table cells.
    let boxes: Vec<String> = targets
        .iter()
        .filter(|t| t.cell.is_none())
        .filter(|t| {
            course
                .slide(&t.slide)
                .and_then(|s| s.object(&t.object))
                .is_some_and(|(o, _)| matches!(o.kind, coursecraft_course::ObjectKind::Text { .. }))
        })
        .map(|t| t.object.clone())
        .collect();
    let mut action: Option<(&'static str, serde_json::Value)> = None;
    let mut hovered_style: Option<String> = None;
    // The same list as Text style in Properties: the built-in styles, then the course's.
    for (i, named) in coursecraft_course::all_text_styles(course)
        .iter()
        .enumerate()
    {
        if i == coursecraft_course::BUILTIN_TEXT_STYLES.len() {
            ui.separator();
        }
        let resp = ui.add_enabled(!boxes.is_empty(), egui::Button::new(&named.name));
        let resp = resp.on_disabled_hover_text(tl!("Text styles apply to text boxes"));
        if !boxes.is_empty() && resp.hovered() {
            hovered_style = Some(named.id.clone());
        }
        if resp.clicked() {
            action = Some((
                "text_style.apply",
                json!({ "id": named.id, "slide": slide, "objects": boxes }),
            ));
        }
    }
    ui.separator();
    let full = course.text_styles.len() >= coursecraft_course::MAX_TEXT_STYLES;
    // Only the reason that applies.
    let why_not = if boxes.is_empty() {
        tl!("Select a text box")
    } else {
        tl!("A course holds at most 50 styles")
    };
    let resp = ui
        .add_enabled(
            !full && !boxes.is_empty(),
            egui::Button::new(tl!("New Style from Selection")),
        )
        .on_disabled_hover_text(why_not);
    if resp.clicked()
        && let Some(object) = boxes.first()
    {
        let name = free_style_name(&course.text_styles);
        action = Some((
            "text_style.create",
            json!({ "name": name, "from_object": { "slide": slide, "object": object } }),
        ));
    }
    if ui.button(tl!("Manage Styles…")).clicked() {
        crate::text_styles_ui::set_manage_open(ui.ctx(), true);
        ui.close();
    }
    if let Some((id, params)) = action {
        editor.ui.hover_preview.clear();
        editor.run(id, params);
        ui.close();
    } else if let Some(style_id) = hovered_style {
        let rev = editor.session.revision;
        let slide_id = editor.selection.slide.clone();
        editor.ui.hover_preview.hover(
            ui.ctx(),
            crate::hover_preview::HoverTarget::TextStyle {
                style_id,
                objects: boxes,
            },
            rev,
            &slide_id,
        );
    }
}
