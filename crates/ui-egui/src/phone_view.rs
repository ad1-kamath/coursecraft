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
/// The phone picture's corner rounding.
const PHONE_RADIUS: u8 = 14;

/// What Phone view remembers between frames.
#[derive(Debug, Default)]
pub struct PhoneViewState {
    key: Option<PhoneKey>,
    frame: Option<PhoneViewFrame>,
    scroll: PhoneScroll,
    scroll_scope: Option<(String, Option<String>)>,
    last_compute: Option<f64>,
    dirty_last_frame: bool,
    course_off: bool,
    slide_off: bool,
    /// Where the phone picture was drawn last frame.
    pub(crate) picture_rect: Option<Rect>,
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
    let course = &editor.session.course;
    let Some(slide) = course.slide(slide_id) else {
        return;
    };
    let revision = editor.session.revision;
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
            && key.width_bits == width_bits
            && key.theme == course.theme
            && key.scroll == scroll_bits
    });
    if same {
        state.dirty_last_frame = false;
        return;
    }
    let elapsed = state.last_compute.map_or(f64::INFINITY, |at| now - at);
    if state.dirty_last_frame && elapsed < THROTTLE_SECS {
        ctx.request_repaint_after(Duration::from_secs_f64(
            (THROTTLE_SECS - elapsed).max(0.001),
        ));
        state.dirty_last_frame = true;
        return;
    }
    let layers: Vec<String> = layer.map(|id| vec![id.to_owned()]).unwrap_or_default();
    let built = compose_phone_view(ctx, course, slide, &layers, state.scroll);
    state.course_off = course.player.phone_layout != PhoneLayout::Column;
    state.slide_off =
        slide.player.as_ref().and_then(|player| player.phone_layout) == Some(PhoneLayout::Scale);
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
        width_bits,
        theme: course.theme.clone(),
        scroll: scroll_bits,
    });
    state.last_compute = Some(now);
    state.dirty_last_frame = true;
    state.computed = state.computed.saturating_add(1);
}

fn object_id_of(item: &DrawItem) -> Option<String> {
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
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return PhonePick::Clear;
    };
    let mut question_hit: Option<(&DrawItem, String)> = None;
    if editor.selection.layer.is_none() && slide.question.is_some() {
        for item in frame.items.iter().rev() {
            if item.opacity <= 0.0 || !item_hit_test_scaled(item, layout, scale) {
                continue;
            }
            if matches!(item.visual, Visual::ChoiceRow { .. })
                && matches!(item.owner, ItemOwner::Object(_))
            {
                break;
            }
            if let Some(key) = question_key_of(item) {
                question_hit = Some((item, key));
                break;
            }
        }
    }
    let mut object_hit: Option<(&DrawItem, String)> = None;
    for item in frame.items.iter().rev() {
        if item.opacity <= 0.0 || matches!(item.visual, Visual::DialogScrim { .. }) {
            continue;
        }
        if !item_hit_test_scaled(item, layout, scale) {
            continue;
        }
        if matches!(item.visual, Visual::ChoiceRow { .. })
            && let ItemOwner::Object(id) = &item.owner
        {
            object_hit = Some((item, id.clone()));
            break;
        }
        if let Some(id) = object_id_of(item)
            && slide.object(&id).is_some()
        {
            object_hit = Some((item, id));
            break;
        }
    }
    if let Some((item, key)) = question_hit {
        let object_wins = object_hit
            .as_ref()
            .is_some_and(|(object, _)| object.rect.area() < item.rect.area());
        if !object_wins {
            return PhonePick::QuestionItem(key);
        }
    }
    if let Some((_, id)) = object_hit {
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
                .slide(&editor.selection.slide)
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
            if editor.selection.layer.is_none() {
                editor.selection.clear_objects();
                editor.ui.group_focus = None;
                editor.ui.question.item_slide = editor.selection.slide.clone();
                editor.ui.question.selected_item = Some(key);
            }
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
    let slide_bg = course
        .slide(slide_id)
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

/// A wheel over the phone picture scrolls the column, not the panel.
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
    if !frame.column || frame.stage.is_none() {
        return None;
    }
    let rect = state.picture_rect?;
    let scale = (rect.width() / frame.size.w as f32).max(1.0e-6);
    let page = rect.height() * 0.9;
    let mut by = 0.0;
    let mut consumed = false;
    ctx.input_mut(|i| {
        i.events.retain(|event| {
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
                consumed = true;
                return false;
            }
            true
        });
        if consumed {
            i.smooth_scroll_delta = egui::Vec2::ZERO;
        }
    });
    if consumed && by.is_finite() && by != 0.0 {
        frame.stage.as_ref().map(|stage| stage.scrolled(by))
    } else {
        None
    }
}

fn selected_controls(editor: &mut Editor, ui: &mut Ui, slide_id: &str) {
    let Some(selected_id) = editor.selection.object.clone() else {
        return;
    };
    let Some((phone, object_id)) = editor
        .session
        .course
        .slide(slide_id)
        .and_then(|slide| slide.object(&selected_id))
        .map(|(object, _)| (object.phone.unwrap_or_default(), object.id.clone()))
    else {
        return;
    };
    let (can_up, can_down, column) = {
        let state = &editor.ui.phone_view;
        match state.frame.as_ref() {
            Some(frame) => {
                let (up, down) = frame.block_neighbors(&object_id).unwrap_or((false, false));
                (up, down, frame.column)
            }
            None => (false, false, false),
        }
    };
    let mut hide = false;
    let mut move_direction: Option<&'static str> = None;
    ui.horizontal_wrapped(|ui| {
        let hide_button = ui
            .add_enabled(!phone.hide, egui::Button::new(tl!("Hide on phones")))
            .on_disabled_hover_text(tl!("This object is hidden on phones"));
        if hide_button.clicked() {
            hide = true;
        }
        let move_button = |ui: &mut Ui, label: &str, enabled: bool, tip: &str| {
            ui.add_enabled(enabled, egui::Button::new(label))
                .on_disabled_hover_text(tip)
                .clicked()
        };
        let reason = if !column {
            tl!("Turn on Phone layout to move blocks")
        } else {
            tl!("Already at the end of the column")
        };
        if move_button(ui, tl!("Move up"), column && can_up, reason) {
            move_direction = Some("up");
        }
        if move_button(ui, tl!("Move down"), column && can_down, reason) {
            move_direction = Some("down");
        }
    });
    if hide {
        let next = PhoneObject {
            hide: true,
            ..phone
        };
        editor.run(
            "object.update",
            json!({ "slide": slide_id, "object": object_id, "phone": phone_json(next) }),
        );
    }
    if let Some(direction) = move_direction {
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
    let (course_off, slide_off) = {
        let state = &editor.ui.phone_view;
        (state.course_off, state.slide_off)
    };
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
    let Some(slide) = editor.session.course.slide(slide_id) else {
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
    if editor.ui.master_view {
        panel_note(
            ui,
            tl!(
                "Phone view shows slides, not slide masters. Leave Master View to see a slide on a phone."
            ),
        );
        return;
    }
    let slide_id = editor.selection.slide.clone();
    if editor.session.course.slide(&slide_id).is_none() {
        panel_note(ui, tl!("Select a slide to see it on a phone."));
        return;
    }
    let now = ui.input(|i| i.time);
    let hovered_phone = {
        let state = &editor.ui.phone_view;
        ui.input(|i| {
            state
                .picture_rect
                .is_some_and(|rect| i.pointer.hover_pos().is_some_and(|pos| rect.contains(pos)))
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
                    ui.heading(tl!("Phone view"));
                    ui.add_space(4.0);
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
                    let selected_objects = editor.selection.ids();
                    let selected_item = editor
                        .selection
                        .object
                        .is_none()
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
                                .slide(&slide_id)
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
