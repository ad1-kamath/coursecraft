//! The right end of the tab strip: Search, then Preview ▾ and Publish, on every tab.
//!
//! Preview and Publish always fit. When the strip gets short Search shrinks first, then
//! Preview and Publish drop their labels, then the contextual tabs drop their captions.

use coursecraft_render::Icon;
use egui::{Align2, FontFamily, FontId, Pos2, Rect, Sense, Ui, pos2, vec2};

use super::spec::{STRIP_PREVIEW, STRIP_PUBLISH};
use super::widgets::{self, SMALL_H};
use crate::{Editor, EditorRequest};

const LABEL: f32 = 12.0;
const GAP: f32 = 4.0;
/// Space kept between the window's edge and Publish.
const EDGE: f32 = 6.0;

/// How much of the strip's right end is drawn, for the width there is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fit {
    /// Preview and Publish show their labels.
    pub labels: bool,
    /// The contextual tabs show the caption that names their tools.
    pub captions: bool,
}

/// What fits in `room`, the width right of the main tabs: the contextual tabs take
/// `tabs` (`captions` of it their captions), Preview and Publish `full` or `compact`.
#[must_use]
pub fn fit(room: f32, tabs: f32, captions: f32, full: f32, compact: f32) -> Fit {
    let labels = room >= tabs + full;
    let buttons = if labels { full } else { compact };
    Fit {
        labels,
        captions: captions <= 0.0 || room >= tabs + buttons,
    }
}

fn label_width(ui: &Ui, text: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(
            text.to_owned(),
            FontId::proportional(LABEL),
            egui::Color32::PLACEHOLDER,
        )
        .size()
        .x
}

/// The widths of Preview and Publish.
fn button_widths(ui: &Ui, labels: bool) -> (f32, f32) {
    if labels {
        (
            // As `widgets::small_with` draws a split control.
            24.0 + label_width(ui, tl!(STRIP_PREVIEW.label)) + 6.0 + 18.0,
            26.0 + label_width(ui, tl!(STRIP_PUBLISH.label)) + 10.0,
        )
    } else {
        (24.0 + 18.0, 30.0)
    }
}

/// The width Preview and Publish take together, with the gaps around them.
#[must_use]
pub fn buttons_width(ui: &Ui, labels: bool) -> f32 {
    let (preview, publish) = button_widths(ui, labels);
    preview + publish + 2.0 * GAP + EDGE
}

/// Draw Preview ▾ and Publish at the end edge of the tab strip; returns the edge facing the tabs.
pub fn show(
    editor: &mut Editor,
    ui: &mut Ui,
    labels: bool,
    requests: &mut Vec<EditorRequest>,
) -> f32 {
    let (preview_w, publish_w) = button_widths(ui, labels);
    let top = ui.max_rect().min.y + (super::STRIP_H - SMALL_H) * 0.5;
    if crate::i18n::is_rtl() {
        let left = ui.max_rect().min.x + EDGE;
        let publish_at = Rect::from_min_size(pos2(left, top), vec2(publish_w, SMALL_H));
        let preview_at =
            Rect::from_min_size(pos2(publish_at.max.x + GAP, top), vec2(preview_w, SMALL_H));
        preview(editor, ui, preview_at, labels, requests);
        publish(editor, ui, publish_at, labels, requests);
        preview_at.max.x
    } else {
        let right = ui.max_rect().max.x - EDGE;
        let publish_at =
            Rect::from_min_size(pos2(right - publish_w, top), vec2(publish_w, SMALL_H));
        let preview_at = Rect::from_min_size(
            pos2(publish_at.min.x - GAP - preview_w, top),
            vec2(preview_w, SMALL_H),
        );
        preview(editor, ui, preview_at, labels, requests);
        publish(editor, ui, publish_at, labels, requests);
        preview_at.min.x
    }
}

fn tip(ui: &Ui, item: &'static super::Item, state: &Result<(), String>) -> String {
    super::tooltip(
        ui.ctx(),
        tl!(item.label),
        super::shortcut_of(item.action),
        super::help::effective_help(item),
        state,
    )
}

fn preview(
    editor: &mut Editor,
    ui: &mut Ui,
    rect: Rect,
    labels: bool,
    requests: &mut Vec<EditorRequest>,
) {
    static ITEM: super::Item = STRIP_PREVIEW;
    let state = super::availability(editor, ITEM.action, None);
    let enabled = state.is_ok();
    let label = tl!(ITEM.label);
    let tip = tip(ui, &ITEM, &state);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("ribbon_strip_preview")
            .max_rect(rect),
    );
    let ui = &mut child;
    // A question-bank slide can't be previewed, the course can: the menu stays on.
    let look = widgets::SmallLook {
        menu_on: !editor.ui.master_view,
        ..Default::default()
    };
    let (main, arrow) = if labels {
        let (main, arrow) = widgets::small_with(ui, ITEM.icon, label, (enabled, false, true), look);
        let Some(arrow) = arrow else {
            return;
        };
        (main, arrow)
    } else {
        widgets::toggle_split_bar(ui, ITEM.icon, label, enabled, false, look)
    };
    let main = main.on_hover_text(&tip);
    let arrow = if enabled || editor.ui.master_view {
        arrow.on_hover_text(&tip)
    } else {
        arrow.on_hover_text(tl!("Preview the course, a scene or the selected slides."))
    };
    if crate::tutorials::is_recording(ui.ctx()) {
        crate::tutorials::record_top_bar(ui.ctx(), "strip.preview", main.rect.union(arrow.rect));
    }
    super::attach_quick_access_context_menu(editor, ui, &main, &ITEM, enabled);
    if enabled && main.clicked() {
        super::run(editor, ITEM.action, &main, requests);
    }
    widgets::split_popup(&main, &arrow, false).show(|ui| {
        super::menu(editor, ui, &ITEM, None, requests);
    });
}

fn publish(
    editor: &mut Editor,
    ui: &mut Ui,
    rect: Rect,
    labels: bool,
    requests: &mut Vec<EditorRequest>,
) {
    static ITEM: super::Item = STRIP_PUBLISH;
    let p = coursecraft_render::palette(ui.ctx());
    let state = super::availability(editor, ITEM.action, None);
    let enabled = state.is_ok();
    let label = tl!(ITEM.label);
    let tip = tip(ui, &ITEM, &state);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(rect, ui.scope_id().with("ribbon_strip_publish"), sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let (fill, ink) = if !enabled {
        (p.input, p.text_disabled)
    } else if resp.is_pointer_button_down_on() {
        (p.accent_pressed, crate::file_page::ON_ACCENT)
    } else if resp.hovered() {
        (p.accent_hover, crate::file_page::ON_ACCENT)
    } else {
        (p.accent, crate::file_page::ON_ACCENT)
    };
    let radius = egui::CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
    ui.painter().rect_filled(rect, radius, fill);
    let rtl = crate::i18n::is_rtl();
    let icon_x = if labels {
        if rtl {
            rect.max.x - 14.0
        } else {
            rect.min.x + 14.0
        }
    } else {
        rect.center().x
    };
    paint_icon(ui, pos2(icon_x, rect.center().y), ITEM.icon, ink);
    if labels {
        let (text_x, align) = if rtl {
            (rect.max.x - 26.0, Align2::RIGHT_CENTER)
        } else {
            (rect.min.x + 26.0, Align2::LEFT_CENTER)
        };
        ui.painter().text(
            pos2(text_x, rect.center().y),
            align,
            label,
            FontId::proportional(LABEL),
            ink,
        );
    }
    crate::widgets::paint_focus_ring(ui, rect, radius, &resp);
    let resp = crate::widgets::with_pointer(resp, enabled).on_hover_text(&tip);
    if crate::tutorials::is_recording(ui.ctx()) {
        crate::tutorials::record_top_bar(ui.ctx(), "strip.publish", resp.rect);
    }
    super::attach_quick_access_context_menu(editor, ui, &resp, &ITEM, enabled);
    if enabled && resp.clicked() {
        super::run(editor, ITEM.action, &resp, requests);
    }
}

fn paint_icon(ui: &Ui, at: Pos2, icon: Icon, color: egui::Color32) {
    ui.painter().text(
        at,
        Align2::CENTER_CENTER,
        icon.codepoint(),
        FontId::new(15.0, FontFamily::Name("phosphor".into())),
        color,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_go_before_captions() {
        let all = Fit {
            labels: true,
            captions: true,
        };
        assert_eq!(fit(500.0, 200.0, 80.0, 190.0, 90.0), all);
        assert_eq!(
            fit(300.0, 200.0, 80.0, 190.0, 90.0),
            Fit {
                labels: false,
                captions: true
            }
        );
        assert_eq!(
            fit(250.0, 200.0, 80.0, 190.0, 90.0),
            Fit {
                labels: false,
                captions: false
            }
        );
        assert_eq!(fit(200.0, 0.0, 0.0, 190.0, 90.0), all);
    }
}
