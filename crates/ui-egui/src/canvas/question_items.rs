//! The prompt and the answer rows of a choice question as canvas items.
//!
//! Each is selectable and has the normal move and resize handles. A drag runs on the hotspot
//! region drag ops (`RegionMove`, `RegionResize`) with the item's key as the drag's id, and
//! its end dispatches `question.set_prompt_frame` or `question.set_choice_frame`, one undo
//! step. Positions come from `coursecraft_course::question_layout`, the same function the
//! player draws with. An answer drawn by its own text box is not an item: the text box is an
//! ordinary object.

use super::drag_handles::{CanvasDrag, DragOp, ResizeHandle, compute_drag_frame};
use super::hit_test::{HANDLE_HIT_PX, get_handle_centers, handle_cursor};
use super::overlays::draw_dashed_rect;
use crate::Editor;
use coursecraft_course::question_layout::{has_own_prompt, question_layout};
use coursecraft_render::{DrawItem, Hit, SlideTransform, Visual};
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};

/// Key of the drawn prompt.
pub(crate) const PROMPT_KEY: &str = "qi:prompt";
const CHOICE_PREFIX: &str = "qi:choice:";

/// Key of the answer `id`.
pub(crate) fn choice_key(id: &str) -> String {
    format!("{CHOICE_PREFIX}{id}")
}

/// Whether a drag id names a question item (and not a hotspot region).
pub(crate) fn is_item_key(key: &str) -> bool {
    key == PROMPT_KEY || key.starts_with(CHOICE_PREFIX)
}

fn to_rect(r: coursecraft_course::Rect) -> Rect {
    Rect::from_min_size(pos2(r.x, r.y), vec2(r.w, r.h))
}

/// The items of the current slide's question, in slide coordinates, back to front.
pub(crate) fn items(editor: &Editor, composed: &[DrawItem]) -> Vec<(String, Rect)> {
    if editor.selection.layer.is_some() {
        return Vec::new();
    }
    let course = &editor.session.course;
    let Some(slide) = course.slide(&editor.selection.slide) else {
        return Vec::new();
    };
    let Some(question) = slide.question.as_ref() else {
        return Vec::new();
    };
    let order: Vec<String> = question.choices.iter().map(|c| c.id.clone()).collect();
    let Some(layout) = question_layout(
        slide,
        course.slide_size.w as f32,
        course.slide_size.h as f32,
        &order,
    ) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if !layout.choices.is_empty() && !has_own_prompt(question) {
        let prompt_rect = composed
            .iter()
            .find(|it| matches!(it.visual, Visual::Prompt { .. }))
            .map_or_else(|| to_rect(layout.prompt), |it| it.rect);
        out.push((PROMPT_KEY.to_owned(), prompt_rect));
    }
    for slot in &layout.choices {
        if slot.object.is_none() {
            let rect = if !slot.placed {
                composed
                    .iter()
                    .find(|it| {
                        matches!(it.visual, Visual::ChoiceRow { .. })
                            && matches!(
                                &it.hit,
                                Hit::Choice(id) | Hit::QuestionChrome(id) if id == &slot.id
                            )
                    })
                    .map_or_else(|| to_rect(slot.rect), |it| it.rect)
            } else {
                to_rect(slot.rect)
            };
            out.push((choice_key(&slot.id), rect));
        }
    }
    out
}

/// The picked item, when it still exists and no object is selected.
fn selected(editor: &Editor, all: &[(String, Rect)]) -> Option<(String, Rect)> {
    if editor.selection.object.is_some() {
        return None;
    }
    let key = editor.ui.question.selected_item.as_deref()?;
    all.iter().find(|(k, _)| k == key).cloned()
}

/// The top-most item under `slide_pos`.
pub(crate) fn hit(
    editor: &Editor,
    composed: &[DrawItem],
    slide_pos: Pos2,
) -> Option<(String, Rect)> {
    items(editor, composed)
        .into_iter()
        .rev()
        .find(|(_, rect)| rect.contains(slide_pos))
}

/// A handle of the picked item, and an item's body.
pub(crate) type PressTargets = (Option<(ResizeHandle, String, Rect)>, Option<(String, Rect)>);

/// What a press at `start` grabs: a handle of the selected item, else an item's body.
pub(crate) fn press_targets(
    editor: &Editor,
    composed: &[DrawItem],
    t: &SlideTransform,
    start: Pos2,
) -> PressTargets {
    let all = items(editor, composed);
    if let Some((key, rect)) = selected(editor, &all) {
        for (h, c) in get_handle_centers(t.to_screen_rect(rect)) {
            if Rect::from_center_size(c, vec2(HANDLE_HIT_PX, HANDLE_HIT_PX)).contains(start) {
                return (Some((h, key, rect)), None);
            }
        }
    }
    if editor.ui.prefs.show_off_slide_objects || t.slide_rect().contains(start) {
        let slide_pos = t.to_slide_pos(start);
        if let Some(found) = all.into_iter().rev().find(|(_, r)| r.contains(slide_pos)) {
            return (None, Some(found));
        }
    }
    (None, None)
}

/// Dispatch the frame an item was dragged to.
pub(crate) fn commit(editor: &mut Editor, key: &str, frame: Rect) {
    let frame_json = serde_json::json!({
        "x": frame.min.x.round(),
        "y": frame.min.y.round(),
        "w": frame.width().round().max(4.0),
        "h": frame.height().round().max(4.0),
    });
    let slide = editor.selection.slide.clone();
    if key == PROMPT_KEY {
        editor.run(
            "question.set_prompt_frame",
            serde_json::json!({ "slide": slide, "frame": frame_json }),
        );
    } else if let Some(choice) = key.strip_prefix(CHOICE_PREFIX) {
        editor.run(
            "question.set_choice_frame",
            serde_json::json!({ "slide": slide, "choice": choice, "frame": frame_json }),
        );
    }
}

/// Start a drag on a picked item.
pub(crate) fn begin_drag(
    editor: &mut Editor,
    op: DragOp,
    key: String,
    orig_frame: Rect,
    start_screen: Pos2,
) {
    editor.ui.question.selected_item = Some(key.clone());
    editor.selection.clear_objects();
    editor.ui.canvas_drag = Some(CanvasDrag {
        op,
        object_id: key,
        orig_frame,
        start_screen,
        frames: Vec::new(),
        alt_duplicate: false,
    });
}

/// Outline every item while no object is selected; the picked item gets handles.
pub(crate) fn draw(
    editor: &Editor,
    composed: &[DrawItem],
    painter: &Painter,
    t: &SlideTransform,
    ui: &Ui,
    current_pointer: Option<Pos2>,
) {
    let all = items(editor, composed);
    if all.is_empty() {
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let picked = selected(editor, &all).map(|(k, _)| k);
    let none_selected = editor.selection.object.is_none();
    let shift = ui.input(|i| i.modifiers.shift);
    for (key, rect) in &all {
        let is_picked = picked.as_deref() == Some(key.as_str());
        if !none_selected && !is_picked {
            continue;
        }
        let mut shown = *rect;
        if let Some(drag) = editor.ui.canvas_drag.as_ref()
            && drag.object_id == *key
            && matches!(drag.op, DragOp::RegionMove | DragOp::RegionResize(_))
        {
            let curr = current_pointer.unwrap_or(drag.start_screen);
            if (curr - drag.start_screen).length() >= 3.0 {
                shown = compute_drag_frame(drag, curr, shift, t.scale());
            }
        }
        let screen = t.to_screen_rect(shown);
        let stroke = if is_picked {
            Stroke::new(2.0, p.accent)
        } else {
            Stroke::new(1.0, p.text_tertiary.gamma_multiply(0.7))
        };
        draw_dashed_rect(painter, screen, stroke);
        if is_picked {
            if editor.ui.canvas_drag.is_none()
                && let Some(pos) = current_pointer
                && let Some((h, _)) = get_handle_centers(screen).into_iter().find(|(_, c)| {
                    Rect::from_center_size(*c, vec2(HANDLE_HIT_PX, HANDLE_HIT_PX)).contains(pos)
                })
            {
                ui.ctx().set_cursor_icon(handle_cursor(h, 0.0));
            }
            for (_, c) in get_handle_centers(screen) {
                let handle = Rect::from_center_size(c, vec2(8.0, 8.0));
                painter.rect_filled(handle, CornerRadius::ZERO, Color32::WHITE);
                painter.rect_stroke(
                    handle,
                    CornerRadius::ZERO,
                    Stroke::new(1.0, p.accent),
                    StrokeKind::Middle,
                );
            }
        }
    }
}
