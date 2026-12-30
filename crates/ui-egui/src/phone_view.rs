//! View › Phone view: the current slide as a phone shows it, beside the slide.
//!
//! The layout is the learner's own ([`PhoneStage`] in `coursecraft-render`), laid out at
//! the slide's first state with the layer open in the editor. It is rebuilt only when the
//! slide, layer, course revision, theme, panel width or scroll changed, and at most ten
//! times a second while an edit is still changing the revision.

use std::time::Duration;

use coursecraft_course::{PhoneFallback, PhoneLayout, PhoneObject};
use coursecraft_render::{
    DrawItem, Highlight, Hit, ItemOwner, PaintClip, PhoneScroll, PhoneViewFrame, SlideTransform,
    Visual, compose_phone_view, item_hit_test_scaled, paint_with_clip,
};
use egui::{CornerRadius, Event, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use serde_json::{Value as Json, json};

use crate::{Editor, tl};

/// How often a continuously changing slide is laid out again.
const THROTTLE_SECS: f64 = 0.1;
/// The phone picture's corner rounding: none, since the slide in it has square corners.
const PHONE_RADIUS: u8 = 0;

/// What Phone view remembers between frames.
#[derive(Debug, Default)]
pub struct PhoneViewState {
    key: Option<PhoneKey>,
    frame: Option<PhoneViewFrame>,
    scroll: PhoneScroll,
    scroll_scope: Option<(String, Option<String>)>,
    last_compute: Option<f64>,
    /// Where the phone picture was drawn last frame (unclipped, for slide transforms).
    pub(crate) picture_rect: Option<Rect>,
    /// The visible portion of the phone picture last frame (clipped to the panel).
    picture_visible_rect: Option<Rect>,
    /// The egui layer the phone picture was painted in (to ignore covered popups).
    picture_layer_id: Option<egui::LayerId>,
    /// How many times the phone layout has been composed (tests and measurements).
    pub(crate) computed: u64,
}

impl PhoneViewState {
    /// The layout drawn last, if any.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn frame(&self) -> Option<&PhoneViewFrame> {
        self.frame.as_ref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PhoneKey {
    slide: String,
    layer: Option<String>,
    revision: u64,
    preview_seq: Option<u64>,
    width_bits: u32,
    theme: coursecraft_course::Theme,
    scroll: (u32, u32),
}

enum PhonePick {
    Object(String),
    QuestionItem(String),
    Clear,
}

fn panel_note(ui: &mut Ui, text: &str) {
    let p = coursecraft_render::palette(ui.ctx());
    ui.label(
        RichText::new(text)
            .color(p.text_secondary)
            .size(coursecraft_render::SIZE_SMALL),
    );
}

fn phone_json(phone: PhoneObject) -> Json {
    if phone.is_empty() {
        Json::Null
    } else {
        json!({
            "hide": phone.hide,
            "keep_with_next": phone.keep_with_next,
            "order": phone.order,
        })
    }
}

fn fallback_sentence(fallback: PhoneFallback) -> &'static str {
    match fallback {
        PhoneFallback::Spotlight => {
            tl!("This slide shows whole on a phone because it has a spotlight.")
        }
        PhoneFallback::FreeDrag => {
            tl!(
                "This slide shows whole on a phone because an object can be dragged anywhere on it."
            )
        }
        PhoneFallback::Empty => {
            tl!("This slide shows whole on a phone because nothing but a background shows on it.")
        }
        PhoneFallback::OneBlock => {
            tl!(
                "This slide shows whole on a phone because everything on it overlaps or belongs together."
            )
        }
        PhoneFallback::SmallTargets => {
            tl!(
                "This slide shows whole on a phone because what stands on its picture would be too small to touch."
            )
        }
    }
}

/// Lay out the slide again if its inputs changed, at most ten times a second while they
/// keep changing. Everything needed to decide is read from the editor here.
fn ensure_frame(
    editor: &mut Editor,
    ctx: &egui::Context,
    slide_id: &str,
    layer: Option<&str>,
    width: f32,
    now: f64,
) {
    let width_bits = if width.is_finite() {
        width.to_bits()
    } else {
        0
    };
    let revision = editor.session.revision;
    let preview_seq = editor.ui.drag_preview.seq_for(revision, slide_id);
    if editor
        .ui
        .drag_preview
        .slide_for(revision, slide_id)
        .or_else(|| editor.session.course.play_slide(slide_id))
        .is_none()
    {
        return;
    }
    let scroll = {
        let course_theme = &editor.session.course.theme;
        let state = &mut editor.ui.phone_view;
        let scope = (slide_id.to_owned(), layer.map(str::to_owned));
        if state.scroll_scope.as_ref() != Some(&scope) {
            state.scroll_scope = Some(scope);
            state.scroll = PhoneScroll::default();
        }
        let scroll_bits = (state.scroll.column.to_bits(), state.scroll.sheet.to_bits());
        let same = state.key.as_ref().is_some_and(|key| {
            key.slide == slide_id
                && key.layer.as_deref() == layer
                && key.revision == revision
                && key.preview_seq == preview_seq
                && key.width_bits == width_bits
                && key.theme == *course_theme
                && key.scroll == scroll_bits
        });
        if same {
            return;
        }
        let same_scope_and_scroll = state.key.as_ref().is_some_and(|key| {
            key.slide == slide_id && key.layer.as_deref() == layer && key.scroll == scroll_bits
        });
        let elapsed = state.last_compute.map_or(f64::INFINITY, |at| now - at);
        if same_scope_and_scroll && state.frame.is_some() && elapsed < THROTTLE_SECS {
            ctx.request_repaint_after(Duration::from_secs_f64(
                (THROTTLE_SECS - elapsed).max(0.001),
            ));
            return;
        }
        state.scroll
    };
    let layers: Vec<String> = layer.map(|id| vec![id.to_owned()]).unwrap_or_default();
    let built = {
        let course = &editor.session.course;
        let Some(slide) = editor
            .ui
            .drag_preview
            .slide_for(revision, slide_id)
            .or_else(|| course.play_slide(slide_id))
        else {
            return;
        };
        compose_phone_view(ctx, course, slide, &layers, scroll)
    };
    let theme = editor.session.course.theme.clone();
    let state = &mut editor.ui.phone_view;
    if let Some(frame) = built {
        state.scroll = frame.scroll;
        state.frame = Some(frame);
    } else {
        state.frame = None;
    }
    let scroll_bits = (state.scroll.column.to_bits(), state.scroll.sheet.to_bits());
    state.key = Some(PhoneKey {
        slide: slide_id.to_owned(),
        layer: layer.map(str::to_owned),
        revision,
        preview_seq,
        width_bits,
        theme,
        scroll: scroll_bits,
    });
    state.last_compute = Some(now);
    state.computed = state.computed.saturating_add(1);
}

fn object_id_of(item: &DrawItem) -> Option<String> {
    if item.hit != Hit::None
        && let ItemOwner::Object(id) = &item.owner
    {
        return Some(id.clone());
    }
    match &item.hit {
        Hit::Object(id) | Hit::DragItem(id) => Some(id.clone()),
        Hit::TextLink { object, .. } => Some(object.clone()),
        Hit::HotspotImage => match &item.owner {
            ItemOwner::Object(id) => Some(id.clone()),
            _ => None,
        },
        _ => None,
    }
}

fn question_key_of(item: &DrawItem) -> Option<String> {
    match &item.visual {
        Visual::Prompt { .. } => Some(crate::canvas::question_items::PROMPT_KEY.to_owned()),
        Visual::ChoiceRow { .. } => match &item.hit {
            Hit::Choice(id) | Hit::QuestionChrome(id) => {
                Some(crate::canvas::question_items::choice_key(id))
            }
            _ => None,
        },
        Visual::FillIn { .. }
        | Visual::SequenceRow { .. }
        | Visual::SequenceButton { .. }
        | Visual::MatchRow { .. }
        | Visual::WordBankText { .. }
        | Visual::WordBankBlank { .. }
        | Visual::WordBankWord { .. } => Some(crate::canvas::question_items::ROWS_KEY.to_owned()),
        _ => None,
    }
}

fn pick_click(
    editor: &Editor,
    frame: &PhoneViewFrame,
    transform: &SlideTransform,
    pos: Pos2,
) -> PhonePick {
    let layout = transform.to_slide_pos(pos);
    let scale = transform.scale();
    let Some(slide) = editor.session.course.play_slide(&editor.selection.slide) else {
        return PhonePick::Clear;
    };
    let mut question_hit: Option<(usize, &DrawItem, String)> = None;
    let mut object_hit: Option<(usize, &DrawItem, String, bool)> = None;
    for (index, item) in frame.items.iter().enumerate().rev() {
        if item.opacity <= 0.0 {
            continue;
        }
        if matches!(item.visual, Visual::DialogScrim { .. }) {
            // A modal dialog sheet dims and blocks everything beneath it.
            break;
        }
        if !item_hit_test_scaled(item, layout, scale) {
            continue;
        }
        if object_hit.is_none() {
            if matches!(item.visual, Visual::ChoiceRow { .. })
                && let ItemOwner::Object(id) = &item.owner
                && let Some((object, layer)) = slide.object(id)
            {
                if !object.locked {
                    object_hit = Some((index, item, id.clone(), layer.is_some()));
                }
                continue;
            }
            if let Some(id) = object_id_of(item)
                && let Some((object, layer)) = slide.object(&id)
            {
                if !object.locked {
                    object_hit = Some((index, item, id, layer.is_some()));
                }
                continue;
            }
        }
        if question_hit.is_none() && slide.question.is_some() {
            if matches!(item.visual, Visual::ChoiceRow { .. })
                && matches!(item.owner, ItemOwner::Object(_))
            {
                continue;
            }
            if let Some(key) = question_key_of(item) {
                question_hit = Some((index, item, key));
            }
        }
    }
    if let Some((q_index, q_item, key)) = question_hit {
        let object_wins = object_hit
            .as_ref()
            .is_some_and(|&(o_index, o_item, _, on_layer)| {
                (on_layer && o_index > q_index) || o_item.rect.area() < q_item.rect.area()
            });
        if !object_wins {
            return PhonePick::QuestionItem(key);
        }
    }
    if let Some((_, _, id, _)) = object_hit {
        return PhonePick::Object(id);
    }
    PhonePick::Clear
}

fn apply_pick(editor: &mut Editor, pick: PhonePick) {
    match pick {
        PhonePick::Object(id) => {
            if let Some((object, layer)) = editor
                .session
                .course
                .play_slide(&editor.selection.slide)
                .and_then(|slide| slide.object(&id))
                .map(|(object, layer)| (object.id.clone(), layer.map(str::to_owned)))
            {
                if editor.selection.layer.is_some() && layer.is_none() {
                    editor.selection.clear_objects();
                }
                editor.selection.layer = layer;
                editor.ui.question.selected_item = None;
                editor.select_object_group(&object);
            }
        }
        PhonePick::QuestionItem(key) => {
            editor.selection.layer = None;
            editor.selection.clear_objects();
            editor.ui.group_focus = None;
            editor.ui.question.item_slide = editor.selection.slide.clone();
            editor.ui.question.selected_item = Some(key);
        }
        PhonePick::Clear => {
            editor.selection.clear_objects();
            editor.ui.question.selected_item = None;
            editor.ui.group_focus = None;
        }
    }
}

fn selected_bounds(
    items: &[DrawItem],
    selected_objects: &[String],
    selected_item: Option<&str>,
) -> Vec<Rect> {
    let mut out = Vec::new();
    for id in selected_objects {
        let rect = items
            .iter()
            .filter(|item| {
                item.opacity > 0.0
                    && (matches!(&item.owner, ItemOwner::Object(owner) if owner == id)
                        || matches!(&item.hit, Hit::Object(hit) | Hit::DragItem(hit) if hit == id))
            })
            .map(|item| item.rect)
            .reduce(|a, b| a.union(b));
        if let Some(rect) = rect {
            out.push(rect);
        }
    }
    if let Some(key) = selected_item {
        let choice_prefix = crate::canvas::question_items::choice_key("");
        let choice_id = key.strip_prefix(&choice_prefix);
        let rect = items
            .iter()
            .filter(|item| item.opacity > 0.0)
            .filter(|item| {
                if key == crate::canvas::question_items::PROMPT_KEY {
                    matches!(item.visual, Visual::Prompt { .. })
                } else if key == crate::canvas::question_items::ROWS_KEY {
                    matches!(
                        item.visual,
                        Visual::FillIn { .. }
                            | Visual::SequenceRow { .. }
                            | Visual::SequenceButton { .. }
                            | Visual::MatchRow { .. }
                            | Visual::WordBankText { .. }
                            | Visual::WordBankBlank { .. }
                            | Visual::WordBankWord { .. }
                    )
                } else if let Some(id) = choice_id {
                    matches!(item.visual, Visual::ChoiceRow { .. })
                        && matches!(&item.hit, Hit::Choice(hit) | Hit::QuestionChrome(hit) if hit == id)
                } else {
                    false
                }
            })
            .map(|item| item.rect)
            .reduce(|a, b| a.union(b));
        if let Some(rect) = rect {
            out.push(rect);
        }
    }
    out
}

fn paint_picture(
    editor: &mut Editor,
    ui: &Ui,
    slide_id: &str,
    picture_rect: Rect,
    selected_objects: &[String],
    selected_item: Option<&str>,
) -> Option<PhonePick> {
    let p = coursecraft_render::palette(ui.ctx());
    let painter = ui.painter_at(picture_rect);
    painter.rect_filled(
        picture_rect,
        CornerRadius::same(PHONE_RADIUS),
        coursecraft_render::PLAYER_GROUND,
    );
    let frame = editor.ui.phone_view.frame.as_ref()?;
    let transform = SlideTransform::fit(picture_rect, frame.size)?;
    let course = &editor.session.course;
    let slide_bg = editor
        .ui
        .drag_preview
        .slide_for(editor.session.revision, slide_id)
        .or_else(|| course.play_slide(slide_id))
        .map(|slide| course.slide_background(slide));
    let source = crate::MemoryMediaSource::from_store(&editor.media);
    paint_with_clip(
        &painter,
        &transform,
        &frame.items,
        Highlight::default(),
        Some((&mut editor.media_cache, &source)),
        Some(&course.theme),
        slide_bg,
        PaintClip::Slide,
    );
    for bounds in selected_bounds(&frame.items, selected_objects, selected_item) {
        let on_screen = transform.to_screen_rect(bounds).intersect(picture_rect);
        if on_screen.is_positive() {
            painter.rect_stroke(
                on_screen.expand(2.0),
                CornerRadius::same(2),
                Stroke::new(2.0, p.accent),
                StrokeKind::Outside,
            );
        }
    }
    painter.rect_stroke(
        picture_rect,
        CornerRadius::same(PHONE_RADIUS),
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    let click_at = if ui.input(|i| i.pointer.primary_clicked()) {
        ui.input(|i| i.pointer.interact_pos())
            .filter(|pos| picture_rect.contains(*pos))
    } else {
        None
    };
    click_at.map(|pos| pick_click(editor, frame, &transform, pos))
}

/// A wheel over the phone picture scrolls the column while it has room to move;
/// otherwise the wheel stays with the outer panel scroll area.
fn scroll_phone_with_wheel(
    editor: &mut Editor,
    ctx: &egui::Context,
    hovered: bool,
) -> Option<PhoneScroll> {
    if !hovered {
        return None;
    }
    let state = &editor.ui.phone_view;
    let frame = state.frame.as_ref()?;
    let stage = frame.stage.as_ref().filter(|_| frame.column)?;
    let rect = state.picture_rect?;
    let scale = (rect.width() / frame.size.w as f32).max(1.0e-6);
    let page = rect.height() * 0.9;
    let mut by = 0.0;
    ctx.input(|i| {
        for event in &i.events {
            if let Event::MouseWheel {
                unit,
                delta,
                modifiers,
                ..
            } = event
                && !modifiers.ctrl
                && !modifiers.command
            {
                let step = match unit {
                    egui::MouseWheelUnit::Point => 1.0,
                    egui::MouseWheelUnit::Line => 30.0,
                    egui::MouseWheelUnit::Page => page,
                };
                by -= delta.y * step / scale;
            }
        }
    });
    if !by.is_finite() || by == 0.0 {
        return None;
    }
    let next = stage.scrolled(by);
    if next == state.scroll {
        return None;
    }
    ctx.input_mut(|i| {
        i.events.retain(|event| {
            !matches!(
                event,
                Event::MouseWheel { modifiers, .. } if !modifiers.ctrl && !modifiers.command
            )
        });
        i.smooth_scroll_delta = egui::Vec2::ZERO;
    });
    Some(next)
}

fn selected_controls(editor: &mut Editor, ui: &mut Ui, slide_id: &str) {
    let selected_ids = editor.selection.ids();
    if selected_ids.is_empty() {
        return;
    }
    let selected_objects: Vec<(String, PhoneObject, bool)> = editor
        .session
        .course
        .play_slide(slide_id)
        .map(|slide| {
            selected_ids
                .iter()
                .filter_map(|id| {
                    slide.object(id).map(|(object, _)| {
                        (
                            object.id.clone(),
                            object.phone.unwrap_or_default(),
                            object.locked,
                        )
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    if selected_objects.is_empty() {
        return;
    }
    let any_locked = selected_objects.iter().any(|(_, _, locked)| *locked);
    let single_block_selection = selected_objects.len() == 1 || editor.selection_is_one_group();
    let (wanted, has_fallback, column, move_target, neighbors) = {
        let state = &editor.ui.phone_view;
        match state.frame.as_ref() {
            Some(frame) => {
                let target = if single_block_selection {
                    selected_objects
                        .iter()
                        .find_map(|(id, _, _)| frame.block_neighbors(id).map(|nb| (id.clone(), nb)))
                } else {
                    None
                };
                let (move_id, nb) = match target {
                    Some((id, nb)) => (Some(id), Some(nb)),
                    None => (None, None),
                };
                (
                    frame.wanted,
                    frame.fallback.is_some(),
                    frame.column,
                    move_id,
                    nb,
                )
            }
            None => (false, false, false, None, None),
        }
    };
    let (can_up, can_down) = neighbors.unwrap_or((false, false));
    let unhidden: Vec<(String, PhoneObject)> = selected_objects
        .iter()
        .filter(|(_, phone, _)| !phone.hide)
        .map(|(id, phone, _)| (id.clone(), *phone))
        .collect();
    let mut hide = false;
    let mut move_direction: Option<&'static str> = None;
    ui.horizontal_wrapped(|ui| {
        let hide_tip = if any_locked {
            tl!("Unlock the object first")
        } else {
            tl!("Already hidden on phones")
        };
        let hide_button = ui
            .add_enabled(
                !any_locked && !unhidden.is_empty(),
                egui::Button::new(tl!("Hide on phones")),
            )
            .on_disabled_hover_text(hide_tip);
        if hide_button.clicked() {
            hide = true;
        }
        let move_button = |ui: &mut Ui, label: &str, enabled: bool, tip: &str| {
            ui.add_enabled(enabled, egui::Button::new(label))
                .on_disabled_hover_text(tip)
                .clicked()
        };
        let reason_for = |at_end_tip: &'static str| {
            if !wanted {
                tl!("Turn on Phone layout to move blocks")
            } else if has_fallback || !column {
                tl!("This slide shows whole on a phone")
            } else if any_locked {
                tl!("Unlock the object first")
            } else if !single_block_selection {
                tl!("Select one object to move it")
            } else if neighbors.is_none() {
                tl!("This object is not in the phone column")
            } else {
                at_end_tip
            }
        };
        if move_button(
            ui,
            tl!("Move up"),
            column && !any_locked && can_up,
            reason_for(tl!("Already at the top of the column")),
        ) {
            move_direction = Some("up");
        }
        if move_button(
            ui,
            tl!("Move down"),
            column && !any_locked && can_down,
            reason_for(tl!("Already at the bottom of the column")),
        ) {
            move_direction = Some("down");
        }
    });
    if hide && !unhidden.is_empty() {
        if let [(object_id, phone)] = unhidden.as_slice() {
            let next = PhoneObject {
                hide: true,
                ..*phone
            };
            editor.run(
                "object.update",
                json!({ "slide": slide_id, "object": object_id, "phone": phone_json(next) }),
            );
        } else {
            let steps: Vec<(String, Json)> = unhidden
                .into_iter()
                .map(|(object_id, phone)| {
                    let next = PhoneObject {
                        hide: true,
                        ..phone
                    };
                    (
                        "object.update".to_owned(),
                        json!({ "slide": slide_id, "object": object_id, "phone": phone_json(next) }),
                    )
                })
                .collect();
            editor.run_batch(&steps);
        }
    }
    if let (Some(direction), Some(object_id)) = (move_direction, move_target) {
        let mut params = json!({
            "slide": slide_id,
            "object": object_id,
            "direction": direction,
        });
        if let Some(layer) = editor.selection.layer.clone() {
            params["layer"] = json!(layer);
        }
        editor.run("object.phone_move", params);
    }
}

fn show_why(editor: &mut Editor, ui: &mut Ui, slide_id: &str) {
    let (wanted, fallback) = {
        let state = &editor.ui.phone_view;
        match state.frame.as_ref() {
            Some(frame) => (frame.wanted, frame.fallback),
            None => (false, None),
        }
    };
    let course_off = editor.session.course.player.phone_layout != PhoneLayout::Column;
    let slide_off = editor
        .session
        .course
        .play_slide(slide_id)
        .and_then(|slide| slide.player.as_ref())
        .and_then(|player| player.phone_layout)
        == Some(PhoneLayout::Scale);
    if !wanted {
        ui.label(tl!(
            "Phone layout is off, so this slide shows whole on a phone."
        ));
        if ui.button(tl!("Turn on Phone layout")).clicked() {
            let mut steps: Vec<(String, Json)> = Vec::new();
            if course_off {
                steps.push((
                    "course.set_player".to_owned(),
                    json!({ "phone_layout": "column" }),
                ));
            }
            if slide_off {
                steps.push((
                    "slide.set_player_overrides".to_owned(),
                    json!({ "slide": slide_id, "phone_layout": Json::Null }),
                ));
            }
            if !steps.is_empty() {
                editor.run_batch(&steps);
            }
        }
        ui.add_space(4.0);
    } else if let Some(fallback) = fallback {
        ui.label(fallback_sentence(fallback));
        ui.add_space(4.0);
    }
}

fn hidden_objects(editor: &Editor, slide_id: &str) -> Vec<(String, String)> {
    let Some(slide) = editor.session.course.play_slide(slide_id) else {
        return Vec::new();
    };
    slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| &layer.objects))
        .filter(|object| !object.is_placeholder() && object.phone.is_some_and(|phone| phone.hide))
        .map(|object| {
            let label = if object.name.trim().is_empty() {
                object.id.clone()
            } else {
                object.name.clone()
            };
            (object.id.clone(), label)
        })
        .collect()
}

/// Draw the Phone view panel body.
pub fn show(editor: &mut Editor, ui: &mut Ui) {
    let clear_picture = |editor: &mut Editor| {
        editor.ui.phone_view.picture_rect = None;
        editor.ui.phone_view.picture_visible_rect = None;
        editor.ui.phone_view.picture_layer_id = None;
    };
    if editor.ui.master_view {
        clear_picture(editor);
        panel_note(
            ui,
            tl!(
                "Phone view shows slides, not slide masters. Leave Master View to see a slide on a phone."
            ),
        );
        return;
    }
    let slide_id = editor.selection.slide.clone();
    if editor.ui.feedback_layouts_view || editor.session.course.is_feedback_layouts(&slide_id) {
        clear_picture(editor);
        panel_note(
            ui,
            tl!(
                "Phone view shows slides, not feedback layouts. Leave Feedback Master to see a slide on a phone."
            ),
        );
        return;
    }
    if editor.session.course.component(&slide_id).is_some() {
        clear_picture(editor);
        panel_note(
            ui,
            tl!("Phone view shows slides, not components. Select a slide to see it on a phone."),
        );
        return;
    }
    let Some(slide) = editor.session.course.play_slide(&slide_id) else {
        clear_picture(editor);
        panel_note(ui, tl!("Select a slide to see it on a phone."));
        return;
    };
    if slide.draw.is_some() {
        clear_picture(editor);
        panel_note(
            ui,
            tl!(
                "This slide draws questions from a question bank. Select a slide in the bank to see it on a phone."
            ),
        );
        return;
    }
    let now = ui.input(|i| i.time);
    let hovered_phone = {
        let state = &editor.ui.phone_view;
        ui.input(|i| i.pointer.hover_pos()).is_some_and(|pos| {
            state
                .picture_visible_rect
                .is_some_and(|rect| rect.is_positive() && rect.contains(pos))
                && state
                    .picture_layer_id
                    .is_none_or(|layer| ui.ctx().layer_id_at(pos) == Some(layer))
        })
    };
    if let Some(next) = scroll_phone_with_wheel(editor, ui.ctx(), hovered_phone) {
        let state = &mut editor.ui.phone_view;
        if state.scroll != next {
            state.scroll = next;
            ui.ctx().request_repaint();
        }
    }
    egui::ScrollArea::vertical()
        .id_salt("phone_view_panel_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::same(coursecraft_render::PANEL_MARGIN as i8))
                .show(ui, |ui| {
                    let width = ui.available_width().max(1.0);
                    let layer = editor.selection.layer.clone();
                    ensure_frame(editor, ui.ctx(), &slide_id, layer.as_deref(), width, now);
                    selected_controls(editor, ui, &slide_id);
                    show_why(editor, ui, &slide_id);
                    let aspect = coursecraft_render::PHONE_VIEWPORT.1 as f32
                        / coursecraft_render::PHONE_VIEWPORT.0.max(1) as f32;
                    let (picture_rect, response) = ui.allocate_exact_size(
                        vec2(width, (width * aspect).max(1.0)),
                        Sense::click(),
                    );
                    editor.ui.phone_view.picture_rect = Some(picture_rect);
                    editor.ui.phone_view.picture_visible_rect =
                        Some(picture_rect.intersect(ui.clip_rect()));
                    editor.ui.phone_view.picture_layer_id = Some(ui.layer_id());
                    let selected_objects = editor.selection.ids();
                    let selected_item = (editor.selection.object.is_none()
                        && editor.selection.layer.is_none()
                        && editor.ui.question.item_slide == slide_id)
                        .then(|| editor.ui.question.selected_item.clone())
                        .flatten();
                    let pick = paint_picture(
                        editor,
                        ui,
                        &slide_id,
                        picture_rect,
                        &selected_objects,
                        selected_item.as_deref(),
                    );
                    if let Some(pick) = pick.filter(|_| response.clicked()) {
                        apply_pick(editor, pick);
                    }
                    let hidden = hidden_objects(editor, &slide_id);
                    if !hidden.is_empty() {
                        ui.add_space(6.0);
                        ui.separator();
                        ui.label(RichText::new(tl!("Hidden on phones")).strong());
                        let mut show_id: Option<String> = None;
                        for (id, label) in &hidden {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(label);
                                if ui.button(tl!("Show")).clicked() {
                                    show_id = Some(id.clone());
                                }
                            });
                        }
                        if let Some(id) = show_id {
                            let phone = editor
                                .session
                                .course
                                .play_slide(&slide_id)
                                .and_then(|slide| slide.object(&id))
                                .and_then(|(object, _)| object.phone)
                                .unwrap_or_default();
                            let next = PhoneObject {
                                hide: false,
                                ..phone
                            };
                            editor.run(
                                "object.update",
                                json!({ "slide": slide_id, "object": id, "phone": phone_json(next) }),
                            );
                        }
                    }
                });
        });
}
