//! Slide view widget and pointer input handling.

use std::sync::Arc;

use coursecraft_course::{Color, Orientation, Question, QuestionKind, Size, Transition, Value};
use coursecraft_logic::{Input, Player};
use egui::{Color32, CornerRadius, Event, PointerButton, Pos2, Rect, Stroke, StrokeKind, Ui};

use crate::compose::{
    DrawItem, Hit, TweenCtx, Visual, compose_with_pointer, compose_with_pointer_tween,
};
use crate::layout::SlideTransform;
use crate::media::{MediaCache, MediaSource, MediaView};
use crate::paint::{self, Highlight};
use crate::phone::PhoneStage;
use crate::phone_view::{PhoneColumn, PhoneWindow, is_press_event, window_rect};

/// The lightbox slide is scaled to this fraction of the slide rect.
pub const LIGHTBOX_SCALE: f32 = 0.85;
/// Opacity of the black backdrop over the base slide.
pub const LIGHTBOX_BACKDROP: f32 = 0.55;
/// Seconds the backdrop takes to fade in.
pub const LIGHTBOX_FADE_SECONDS: f64 = 0.18;

/// The screen rect of the box that holds a lightboxed slide.
#[must_use]
pub fn lightbox_box_rect(slide_rect: Rect, slide_size: coursecraft_course::Size) -> Option<Rect> {
    if !slide_rect.is_positive()
        || !slide_rect.is_finite()
        || slide_size.w == 0
        || slide_size.h == 0
    {
        return None;
    }
    let size = egui::vec2(
        slide_rect.width() * LIGHTBOX_SCALE,
        slide_rect.height() * LIGHTBOX_SCALE,
    );
    if !size.x.is_finite() || !size.y.is_finite() || size.x <= 0.0 || size.y <= 0.0 {
        return None;
    }
    Some(Rect::from_center_size(slide_rect.center(), size))
}

/// The close button at the top-right of a lightbox box.
#[must_use]
pub fn lightbox_close_rect(box_rect: Rect) -> Option<Rect> {
    const BUTTON: f32 = 32.0;
    const INSET: f32 = 8.0;
    if !box_rect.is_positive() || !box_rect.is_finite() {
        return None;
    }
    Some(Rect::from_min_size(
        egui::pos2(box_rect.right() - INSET - BUTTON, box_rect.top() + INSET),
        egui::vec2(BUTTON, BUTTON),
    ))
}

/// An enlarged picture is fitted inside this fraction of the stage.
pub const ZOOM_FIT: f32 = 0.9;
/// Opacity of the black backdrop behind an enlarged picture.
pub const ZOOM_BACKDROP: f32 = 0.72;

/// Where an enlarged picture and its close button sit, in screen coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoomLayout {
    /// The picture, fitted to [`ZOOM_FIT`] of the stage and centred.
    pub picture: Rect,
    /// The close button, at the picture's top-right corner.
    pub close: Rect,
}

/// The largest rect with the aspect of `w` by `h` that fits [`ZOOM_FIT`] of `stage`,
/// centred in it. `None` for an empty stage or a frame with no area.
#[must_use]
pub fn zoom_picture_rect(stage: Rect, w: f32, h: f32) -> Option<Rect> {
    if !stage.is_positive() || !stage.is_finite() {
        return None;
    }
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return None;
    }
    let scale = (stage.width() * ZOOM_FIT / w).min(stage.height() * ZOOM_FIT / h);
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    Some(Rect::from_center_size(
        stage.center(),
        egui::vec2(w * scale, h * scale),
    ))
}

/// The layout of the open enlarged picture over `stage` (the screen rect of the slide),
/// from the picture's frame. `None` when no picture is enlarged.
#[must_use]
pub fn zoom_layout(player: &Player<'_>, stage: Rect) -> Option<ZoomLayout> {
    let id = player.zoomed_object()?;
    let (object, _) = player.current_slide()?.object(id)?;
    let picture = zoom_picture_rect(stage, object.frame.w, object.frame.h)?;
    let close = lightbox_close_rect(picture)?;
    Some(ZoomLayout { picture, close })
}

/// Where a video opened in a new window and its close button sit, in screen coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoWindowLayout {
    /// The video window, fitted to [`ZOOM_FIT`] of the stage and centred.
    pub video: Rect,
    /// The close button, at the video window's top-right corner.
    pub close: Rect,
}

/// The layout of the open video overlay window over `stage` (the screen rect of the slide),
/// from the video's frame. `None` when no video window is open.
#[must_use]
pub fn video_window_layout(player: &Player<'_>, stage: Rect) -> Option<VideoWindowLayout> {
    let id = player.video_window_object()?;
    let (object, _) = player.current_slide()?.object(id)?;
    let video = zoom_picture_rect(stage, object.frame.w, object.frame.h)?;
    let close = video_window_close_rect(stage, video)?;
    Some(VideoWindowLayout { video, close })
}

/// The close button of the video window. It sits just outside the video (above its top-right
/// corner, or else to its right) so the web player's video element never covers it; only when
/// neither fits on the stage does it fall back inside the video's top-right corner.
fn video_window_close_rect(stage: Rect, video: Rect) -> Option<Rect> {
    const BUTTON: f32 = 32.0;
    const GAP: f32 = 4.0;
    if !video.is_positive() || !video.is_finite() || !stage.is_finite() {
        return None;
    }
    let above = Rect::from_min_size(
        egui::pos2(video.right() - BUTTON, video.top() - GAP - BUTTON),
        egui::vec2(BUTTON, BUTTON),
    );
    if stage.contains_rect(above) {
        return Some(above);
    }
    let beside = Rect::from_min_size(
        egui::pos2(video.right() + GAP, video.top()),
        egui::vec2(BUTTON, BUTTON),
    );
    if stage.contains_rect(beside) {
        return Some(beside);
    }
    lightbox_close_rect(video)
}

/// Items above the topmost visible dialog scrim, or all items when no dialog
/// scrim is present. Everything behind the scrim is non-interactive.
fn live_items(items: &[DrawItem]) -> &[DrawItem] {
    match items
        .iter()
        .rposition(|item| matches!(item.visual, Visual::DialogScrim { .. }) && item.opacity > 0.0)
    {
        Some(scrim_idx) => items.get(scrim_idx + 1..).unwrap_or(&[]),
        None => items,
    }
}

/// Keep hover over the resting frame when a pointer state moves or shrinks
/// the object. An overlapping item drawn above it still takes precedence.
fn hover_held_object(
    player: Option<&Player<'_>>,
    hovered: Option<&Hit>,
    items: &[DrawItem],
    slide_pos: Pos2,
    hit: &Option<Hit>,
) -> Option<String> {
    let Some(Hit::Object(old)) = hovered else {
        return None;
    };
    if hit.as_ref() == Some(&Hit::Object(old.clone())) {
        return None;
    }
    let live = live_items(items);
    let held_idx = live.iter().rposition(|item| {
        !item.is_state_extra && item.opacity > 0.0 && item.hit == Hit::Object(old.clone())
    })?;
    let item = live.get(held_idx)?;
    let held_by_frame = player.is_some_and(|p| {
        crate::compose::resting_hover_hold_contains(p, old, item.clip_rect, slide_pos)
    });
    let held_by_scale = if item.anim.state_scale.is_finite()
        && item.anim.state_scale > 0.0
        && item.anim.state_scale < 1.0
    {
        if item.clip_rect.is_some_and(|clip| !clip.contains(slide_pos)) {
            false
        } else {
            let scale = item.anim.state_scale.max(f32::MIN_POSITIVE);
            let unscaled = Rect::from_center_size(item.rect.center(), item.rect.size() / scale);
            let local = crate::compose::item_local_point(item, slide_pos);
            unscaled.contains(local)
        }
    } else {
        false
    };
    if !held_by_frame && !held_by_scale {
        return None;
    }
    let steals = match hit {
        None => false,
        Some(other) => live
            .iter()
            .rposition(|candidate| candidate.hit != Hit::None && candidate.hit == *other)
            .is_some_and(|idx| idx > held_idx),
    };
    (!steals).then(|| old.clone())
}

/// Find the topmost hit target under `slide_pos` in slide coordinates.
///
/// Returns `None` if `slide_pos` contains non-finite numbers, or if no item
/// contains the point. A text link wins over the object that carries it.
/// An open marker card shields the objects behind it with `Some(Hit::None)`.
#[must_use]
pub fn hit_test(items: &[DrawItem], slide_pos: Pos2) -> Option<Hit> {
    if !slide_pos.x.is_finite() || !slide_pos.y.is_finite() {
        return None;
    }
    for (idx, item) in items.iter().enumerate().rev() {
        if item.opacity <= 0.0 {
            continue;
        }
        if matches!(item.visual, Visual::DialogScrim { .. }) && item.opacity > 0.0 {
            return None;
        }
        if let Some(card) = item.marker_card_rect()
            && card.contains(slide_pos)
            && !crate::paint::marker_dot_bounds(item).is_some_and(|dot| dot.contains(slide_pos))
        {
            return Some(Hit::None);
        }
        if let Some(link) = crate::compose::item_link_at(item, slide_pos)
            && let Hit::Object(object) = &item.hit
        {
            return Some(Hit::TextLink {
                object: object.clone(),
                link: link.link.clone(),
            });
        }
        if item.hit != Hit::None && crate::compose::item_hit_test(item, slide_pos) {
            if let Hit::Object(object) = &item.hit
                && let Some(link) = items[..idx]
                    .iter()
                    .rev()
                    .filter(|other| other.opacity > 0.0 && other.hit == item.hit)
                    .find_map(|other| crate::compose::item_link_at(other, slide_pos))
            {
                return Some(Hit::TextLink {
                    object: object.clone(),
                    link: link.link.clone(),
                });
            }
            return Some(item.hit.clone());
        }
    }
    None
}

/// The [`ItemDrag::item`] id word bank chip drags use (`wb:<bank index>`), so
/// they can share the drag machinery with drag-and-drop items and objects.
fn word_bank_drag_id(bank: usize) -> String {
    format!("wb:{bank}")
}

/// The bank index a word bank chip drag names, if `item` is one.
fn parse_word_bank_drag(item: &str) -> Option<usize> {
    item.strip_prefix("wb:")?.parse::<usize>().ok()
}

/// The [`ItemDrag::item`] id a filled word bank blank drag uses
/// (`wb-blank:<blank>:<bank>`), naming the source blank and the bank
/// index of the word sitting in it.
fn word_bank_blank_drag_id(blank: usize, bank: usize) -> String {
    format!("wb-blank:{blank}:{bank}")
}

/// The `(blank, bank)` a filled-blank drag names, if `item` is one.
fn parse_word_bank_blank_drag(item: &str) -> Option<(usize, usize)> {
    let rest = item.strip_prefix("wb-blank:")?;
    let (blank, bank) = rest.split_once(':')?;
    Some((blank.parse::<usize>().ok()?, bank.parse::<usize>().ok()?))
}

/// A drag gesture that has not been released yet. Render-only; the runtime hears `drag_dropped` or `object_dropped`.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemDrag {
    pub item: String,
    /// Composed rect at the press, in slide coordinates.
    pub origin: egui::Rect,
    /// Press position in slide coordinates.
    pub press: Pos2,
    /// Latest pointer position in slide coordinates.
    pub current: Pos2,
    /// Whether this is a draggable object drag (vs question drag item).
    pub is_draggable_object: bool,
    /// Targets this drag can drop on (for draggable objects).
    pub targets: Vec<String>,
    /// The slide rectangle in slide coordinates, used to keep a draggable
    /// object on the slide while it follows the pointer.
    pub bounds: Option<egui::Rect>,
    /// The drop target currently under the dragged item's centre, if any.
    pub over_target: Option<String>,
    /// Extra overhang around `origin` from a state `scale` on each side.
    pub scaled_pad: egui::Vec2,
}

/// A slider or dial being dragged. Render-only; the runtime hears `set_input_value`.
#[derive(Debug, Clone, PartialEq)]
pub struct ValueDrag {
    pub object: String,
    pub last: f64,
    /// Pointer relative to the thumb centre in the control's local slide coordinates.
    pub grab_offset: egui::Vec2,
}

/// A scrolling panel being dragged. Render-only; the runtime hears `panel_scrolled`.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelDrag {
    pub object: String,
    pub start_offset: f32,
    pub start: Pos2,
    pub viewport: f32,
    pub content_height: f32,
    /// True when the gesture began on the scrollbar thumb.
    pub on_thumb: bool,
    /// Slide pixels of scroll per slide pixel of pointer travel.
    pub ratio: f32,
    pub moved: bool,
}

/// How long a finger rests on an object for a right click.
const LONG_PRESS_S: f64 = 0.8;

/// The object a right click on `hit` belongs to.
fn right_click_object(hit: Hit) -> Option<String> {
    match hit {
        Hit::Object(object) | Hit::DragItem(object) | Hit::TextLink { object, .. } => Some(object),
        _ => None,
    }
}

/// Presentational pointer state machine for the slide view.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PointerState {
    pub hovered: Option<Hit>,
    pub hovered_question: Option<Hit>,
    pub pressed_question: Option<Hit>,
    pub touch_active: bool,
    pub last_pointer_was_touch: bool,
    pub pressed: Option<Hit>,
    /// Active drag of a drag-and-drop item. Escape or a disappearing item cancels it.
    pub drag: Option<ItemDrag>,
    /// Slider or dial being dragged.
    pub value_drag: Option<ValueDrag>,
    /// Scrolling panel content or scrollbar being dragged.
    pub panel_drag: Option<PanelDrag>,
    /// Drop-target ids for the unlocked drag-and-drop question on this frame.
    pub drop_targets: Vec<String>,
    /// Word bank: a bank word picked up with a click, waiting for a blank.
    pub word_bank_pick: Option<usize>,
    /// Draggable object specs for objects that can be dragged: `(object_id, targets)`.
    pub draggable_specs: Vec<(String, Vec<String>)>,
    /// The slide rectangle in slide coordinates, if known.
    pub slide_bounds: Option<egui::Rect>,
    /// Object whose hover the keyboard focus is holding, if any.
    pub(crate) keyboard_hover: Option<String>,
    /// Last pointer position seen, for wheel events (which carry no position).
    pub(crate) last_pointer: Option<Pos2>,
    /// Whether a marker label is open, so a background click closes it.
    pub(crate) markers_open: bool,
    /// Whether a visible layer with `prevent_base_clicks` blocks base question input.
    pub(crate) base_clicks_prevented: bool,
    /// Base-layer object ids for the current slide, set by the slide view so a
    /// `prevent_base_clicks` layer blocks hover only on base objects, never on
    /// the layer's own objects. `None` when the caller has not supplied the
    /// list (direct `PointerState` use in tests): then the prevented flag
    /// alone blocks object hover, as it already blocks question input.
    pub(crate) base_object_ids: Option<Vec<String>>,
    /// Whether the current primary press started inside the uncovered slide rect.
    pub(crate) pressed_on_slide: bool,
    /// Double-click detector for slide objects.
    pub(crate) double_click: coursecraft_logic::DoubleClickTracker,
    /// Current frame time in seconds, used for double-click detection.
    pub(crate) current_time_s: f64,
    /// Whether the active slide has any enabled `DoubleClick` trigger.
    pub(crate) has_double_click_triggers: bool,
    /// Object under the pointer when the right button went down.
    pub(crate) right_pressed: Option<String>,
    /// When the current primary press started, in seconds, for the long press.
    pub(crate) pressed_at_s: f64,
    /// Whether the active slide has any enabled `ClickOutside` trigger.
    pub(crate) has_click_outside_triggers: bool,
    /// Whether host chrome owns the slide pointer (review pin placement):
    /// pointer events are tracked for position only and never reach slide
    /// objects, start a drag, or pick up a word bank word.
    pub pointer_blocked: bool,
    /// The column a phone shows the slide in. Positions here are places in it.
    pub(crate) phone: Option<Arc<PhoneStage>>,
}

impl PointerState {
    /// Create a new, empty pointer state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the current frame time in milliseconds (used in tests for double-click timing).
    pub fn set_time_ms(&mut self, ms: u64) {
        self.current_time_s = (ms as f64) / 1000.0;
    }

    /// Set the current frame time in seconds (used in tests for sub-millisecond double-click timing).
    pub fn set_time_secs(&mut self, secs: f64) {
        self.current_time_s = secs;
    }

    /// Whether hover on `id` is blocked because a visible `prevent_base_clicks`
    /// layer covers the base layer (BH-A9). Layer objects are never blocked.
    fn hover_blocked(&self, id: &str) -> bool {
        if !self.base_clicks_prevented {
            return false;
        }
        match &self.base_object_ids {
            Some(base_ids) => base_ids.iter().any(|base_id| base_id == id),
            None => true,
        }
    }

    /// Drop hovered or pressed items if they are no longer in `items`.
    ///
    /// When the active slide changes, old hover/pressed objects vanish from
    /// composition and are dropped silently without emitting [`Input::HoverEnd`].
    pub fn prune_uncomposed(&mut self, items: &[DrawItem]) {
        self.prune_uncomposed_with_inputs(items, &mut Vec::new());
    }

    /// Drop every in-progress pointer gesture without emitting inputs: no
    /// drag, value drag or panel drag continues, no word stays picked up,
    /// and nothing stays pressed or hovered. Host chrome that took the
    /// gesture over (placing a review pin) calls this so the course never
    /// learns the gesture happened.
    pub fn cancel_pointer_gesture(&mut self) {
        self.drag = None;
        self.value_drag = None;
        self.panel_drag = None;
        self.word_bank_pick = None;
        self.pressed = None;
        self.right_pressed = None;
        self.hovered = None;
        self.double_click.reset();
    }

    /// End what the pointer is doing on the slide, because the slide moves under it. What the
    /// learner chose with a click that is over, such as a picked word, stays.
    fn end_gesture(&mut self, out: &mut Vec<Input>) {
        self.cancel_drag(out);
        if let Some(Hit::Object(object)) = self.hovered.take()
            && self.keyboard_hover.as_deref() != Some(object.as_str())
        {
            out.push(Input::HoverEnd { object });
        }
        let pick = self.word_bank_pick;
        self.cancel_pointer_gesture();
        self.word_bank_pick = pick;
    }

    /// Whether the primary press that ends now was a long press on a touch
    /// screen, the touch form of a right click.
    fn was_long_press(&self) -> bool {
        self.last_pointer_was_touch && self.current_time_s - self.pressed_at_s >= LONG_PRESS_S
    }

    /// Cancel any active pointer drag and clear its `drag_over` state if needed.
    fn cancel_drag(&mut self, out: &mut Vec<Input>) {
        if let Some(drag) = self.drag.take()
            && drag.over_target.is_some()
        {
            out.push(Input::DragOver {
                item: drag.item,
                target: None,
            });
        }
    }

    /// Like [`PointerState::prune_uncomposed`], and appends any cancellation
    /// inputs (such as clearing `drag_over` on a vanished drag) to `out`.
    pub fn prune_uncomposed_with_inputs(&mut self, items: &[DrawItem], out: &mut Vec<Input>) {
        let live = live_items(items);
        if let Some(Hit::Object(id)) = &self.hovered
            && self.hover_blocked(id)
        {
            // A modal layer now covers this base object; drop its hover
            // silently, as for a vanished item.
            self.hovered = None;
        }
        if let Some(ref hit) = self.hovered
            && !live.iter().any(|item| &item.hit == hit)
        {
            self.hovered = None;
        }
        if let Some(ref hit) = self.pressed
            && !live.iter().any(|item| &item.hit == hit)
        {
            self.pressed = None;
        }
        // A picked-up word whose chip is no longer composed (slide
        // change, the word placed or used up) must not stay picked up
        // for another slide's bank at the same index.
        if let Some(pick) = self.word_bank_pick
            && !live
                .iter()
                .any(|item| matches!(&item.hit, Hit::WordBankWord(bank) if *bank == pick))
        {
            self.word_bank_pick = None;
        }
        if let Some(drag) = &self.drag {
            let alive = live.iter().any(|item| {
                if drag.is_draggable_object {
                    matches!(&item.hit, Hit::Object(id) if id == &drag.item)
                } else {
                    matches!(&item.hit, Hit::DragItem(id) if id == &drag.item)
                        || matches!(&item.hit, Hit::WordBankWord(bank)
                            if parse_word_bank_drag(&drag.item) == Some(*bank))
                        || matches!(&item.hit, Hit::WordBankBlank(blank)
                            if parse_word_bank_blank_drag(&drag.item).map(|(source, _)| source)
                                == Some(*blank))
                }
            });
            if !alive {
                self.cancel_drag(out);
                self.pressed = None;
            }
        }
        if let Some(drag) = &self.value_drag
            && !live
                .iter()
                .any(|item| matches!(&item.hit, Hit::Object(id) if id == &drag.object))
        {
            self.value_drag = None;
            self.pressed = None;
        }
        if let Some(drag) = &self.panel_drag
            && !live
                .iter()
                .any(|item| matches!(&item.hit, Hit::Object(id) if id == &drag.object))
        {
            self.panel_drag = None;
            self.pressed = None;
        }
    }

    /// Process a single egui event and append any resulting runtime inputs to `out`.
    pub fn handle_event(
        &mut self,
        event: &Event,
        t: &SlideTransform,
        items: &[DrawItem],
        covered: &dyn Fn(Pos2) -> bool,
        out: &mut Vec<Input>,
    ) {
        self.handle_player_event(None, event, t, items, covered, out);
    }

    #[allow(clippy::cognitive_complexity)]
    fn handle_player_event(
        &mut self,
        player: Option<&Player<'_>>,
        event: &Event,
        t: &SlideTransform,
        items: &[DrawItem],
        covered: &dyn Fn(Pos2) -> bool,
        out: &mut Vec<Input>,
    ) {
        // Host chrome owns the pointer (placing a review pin): keep the
        // last position for wheel-free purposes only and let nothing reach
        // the slide, not even hover or the start of a drag.
        if self.pointer_blocked {
            if let Event::PointerMoved(pos) = event {
                self.last_pointer = Some(*pos);
            }
            return;
        }
        // Pointer looks and in-progress state blends affect picking, but the
        // runtime applies the release coordinates to its own frame.
        let phone = self.phone.clone();
        let drag_origin = |id: &str, item: &DrawItem| {
            player
                .and_then(|p| p.object_current_bounds(id))
                .and_then(|frame| crate::compose::validate_frame(&frame))
                .and_then(|frame| match &phone {
                    Some(phone) => phone.drawn_rect(id, frame),
                    None => Some(frame),
                })
                .unwrap_or(item.rect)
        };
        // A block of the column can be drawn larger or smaller than on the slide.
        let drawn_scale = |id: &str| phone.as_ref().map_or(1.0, |phone| phone.scale_of(id));
        match event {
            Event::MouseWheel { unit, delta, .. } => {
                let Some(pos) = self.last_pointer else {
                    return;
                };
                if !t.slide_rect().contains(pos) || covered(pos) {
                    return;
                }
                let slide_pos = t.to_slide_pos(pos);
                let Some((object, offset, content, viewport, _)) = panel_at(items, slide_pos)
                else {
                    return;
                };
                let drawn = drawn_scale(&object);
                let viewport = viewport / drawn;
                let unit = match unit {
                    egui::MouseWheelUnit::Point => 1.0,
                    egui::MouseWheelUnit::Line => 30.0,
                    egui::MouseWheelUnit::Page => viewport.max(40.0),
                };
                let scale = (t.scale() * drawn).max(1e-6);
                let delta_slide = delta.y * unit / scale;
                if !delta_slide.is_finite() {
                    return;
                }
                let next =
                    coursecraft_course::clamp_panel_offset(content, viewport, offset - delta_slide);
                out.push(Input::PanelScrolled {
                    object: object.to_owned(),
                    offset: next,
                });
            }
            Event::PointerMoved(pos) => {
                self.last_pointer = Some(*pos);
                let slide_pos = t.to_slide_pos(*pos);
                if let Some(drag) = &mut self.drag {
                    if slide_pos.x.is_finite() && slide_pos.y.is_finite() {
                        drag.current = slide_pos;
                        clamp_draggable(drag);
                        let next =
                            drag_over_target(drag, *pos, t, items, &self.drop_targets, covered);
                        if next != drag.over_target {
                            drag.over_target = next.clone();
                            out.push(Input::DragOver {
                                item: drag.item.clone(),
                                target: next,
                            });
                        }
                    }
                    return;
                }
                if let Some(drag) = &mut self.value_drag {
                    if slide_pos.x.is_finite()
                        && slide_pos.y.is_finite()
                        && let Some(item) = live_items(items).iter().find(|item| {
                            !item.is_state_extra
                                && matches!(&item.hit, Hit::Object(id) if id == &drag.object)
                        })
                        && let Some(Value::Number(number)) =
                            input_value_with_offset(item, slide_pos, drag.grab_offset)
                        && (number - drag.last).abs() > f64::EPSILON
                    {
                        drag.last = number;
                        out.push(Input::SetInputValue {
                            object: drag.object.clone(),
                            value: Value::Number(number),
                        });
                    }
                    return;
                }
                if let Some(drag) = &mut self.panel_drag {
                    let panel_live = live_items(items)
                        .iter()
                        .any(|item| matches!(&item.hit, Hit::Object(id) if id == &drag.object));
                    if panel_live && slide_pos.x.is_finite() && slide_pos.y.is_finite() {
                        let delta = slide_pos.y - drag.start.y;
                        if !drag.moved && delta.abs() > 3.0 {
                            drag.moved = true;
                        }
                        if drag.moved {
                            // Content drags follow the finger (opposite); thumb drags follow the thumb.
                            let offset = if drag.on_thumb {
                                drag.start_offset + delta * drag.ratio
                            } else {
                                drag.start_offset - delta * drag.ratio
                            };
                            let offset = coursecraft_course::clamp_panel_offset(
                                drag.content_height,
                                drag.viewport,
                                offset,
                            );
                            out.push(Input::PanelScrolled {
                                object: drag.object.clone(),
                                offset,
                            });
                        }
                    }
                    return;
                }
                if t.slide_rect().contains(*pos) && !covered(*pos) {
                    let slide_pos = t.to_slide_pos(*pos);
                    let mut hit = hit_test(items, slide_pos);
                    // The frame an object rests in is a place on the slide, not in the column.
                    let resting = player.filter(|_| phone.is_none());
                    if let Some(held) =
                        hover_held_object(resting, self.hovered.as_ref(), items, slide_pos, &hit)
                    {
                        hit = Some(Hit::Object(held));
                    }
                    match hit {
                        Some(Hit::Object(id)) => {
                            let held_by_keyboard =
                                self.keyboard_hover.as_deref() == Some(id.as_str());
                            if self.hover_blocked(&id) {
                                // A modal `prevent_base_clicks` layer blocks hover
                                // on base objects: no HoverStart, and any hover the
                                // pointer held ends (BH-A9).
                                if let Some(Hit::Object(old)) = self.hovered.take()
                                    && self.keyboard_hover.as_deref() != Some(old.as_str())
                                {
                                    out.push(Input::HoverEnd { object: old });
                                }
                                self.hovered = None;
                            } else if self.hovered.as_ref() == Some(&Hit::Object(id.clone())) {
                                // The pointer already holds this hover.
                            } else if held_by_keyboard {
                                // Keyboard focus holds it; do not duplicate hover_start.
                                if let Some(Hit::Object(old)) = self.hovered.take()
                                    && self.keyboard_hover.as_deref() != Some(old.as_str())
                                {
                                    out.push(Input::HoverEnd { object: old });
                                }
                            } else {
                                if let Some(Hit::Object(old)) = self.hovered.take()
                                    && self.keyboard_hover.as_deref() != Some(old.as_str())
                                {
                                    out.push(Input::HoverEnd { object: old });
                                }
                                out.push(Input::HoverStart { object: id.clone() });
                                self.hovered = Some(Hit::Object(id.clone()));
                            }
                        }
                        Some(Hit::Choice(_))
                        | Some(Hit::SequenceMove { .. })
                        | Some(Hit::QuestionChrome(_))
                        | Some(Hit::HotspotImage)
                        | Some(Hit::DragItem(_))
                        | Some(Hit::WordBankBlank(_))
                        | Some(Hit::WordBankWord(_))
                        | Some(Hit::TextLink { .. })
                        | Some(Hit::None)
                        | None => {
                            if let Some(Hit::Object(old)) = self.hovered.take()
                                && self.keyboard_hover.as_deref() != Some(old.as_str())
                            {
                                out.push(Input::HoverEnd { object: old });
                            }
                            self.hovered = None;
                        }
                    }
                } else {
                    if let Some(Hit::Object(old)) = self.hovered.take()
                        && self.keyboard_hover.as_deref() != Some(old.as_str())
                    {
                        out.push(Input::HoverEnd { object: old });
                    }
                    self.hovered = None;
                }
            }
            Event::PointerButton {
                pos,
                button: PointerButton::Secondary,
                pressed,
                ..
            } => {
                let object = if t.slide_rect().contains(*pos) && !covered(*pos) {
                    hit_test(items, t.to_slide_pos(*pos)).and_then(right_click_object)
                } else {
                    None
                };
                if *pressed {
                    self.right_pressed = object;
                } else if let Some(pressed_on) = self.right_pressed.take()
                    && object.as_ref() == Some(&pressed_on)
                    && player.is_some_and(|p| p.listens_for_right_click(&pressed_on))
                {
                    out.push(Input::RightClick { object: pressed_on });
                }
            }
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                ..
            } => {
                let hit = if t.slide_rect().contains(*pos) && !covered(*pos) {
                    let slide_pos = t.to_slide_pos(*pos);
                    hit_test(items, slide_pos)
                } else {
                    None
                };

                if *pressed {
                    let slide_pos = t.to_slide_pos(*pos);
                    self.pressed = hit.clone();
                    self.pressed_at_s = self.current_time_s;
                    self.pressed_on_slide = t.slide_rect().contains(*pos) && !covered(*pos);
                    self.cancel_drag(out);
                    self.value_drag = None;
                    self.panel_drag = None;
                    if let Some(Hit::DragItem(id)) = &hit
                        && !self.base_clicks_prevented
                        && slide_pos.x.is_finite()
                        && slide_pos.y.is_finite()
                        && let Some(item) = items.iter().rev().find(|it| {
                            !it.is_state_extra
                                && matches!(&it.hit, Hit::DragItem(drag_id) if drag_id == id)
                        })
                    {
                        self.drag = Some(ItemDrag {
                            item: id.clone(),
                            origin: drag_origin(id, item),
                            press: slide_pos,
                            current: slide_pos,
                            is_draggable_object: false,
                            targets: self.drop_targets.clone(),
                            bounds: self.slide_bounds,
                            over_target: None,
                            scaled_pad: egui::Vec2::ZERO,
                        });
                    }
                    if let Some(Hit::WordBankWord(bank)) = &hit
                        && !self.base_clicks_prevented
                        && slide_pos.x.is_finite()
                        && slide_pos.y.is_finite()
                        && let Some(item) = items.iter().rev().find(|it| {
                            !it.is_state_extra
                                && matches!(&it.hit, Hit::WordBankWord(b) if b == bank)
                        })
                    {
                        self.drag = Some(ItemDrag {
                            item: word_bank_drag_id(*bank),
                            origin: item.rect,
                            press: slide_pos,
                            current: slide_pos,
                            is_draggable_object: false,
                            targets: Vec::new(),
                            bounds: self.slide_bounds,
                            over_target: None,
                            scaled_pad: egui::Vec2::ZERO,
                        });
                    }
                    // A filled blank can be dragged: dropping it on another
                    // blank moves its word there, dropping it anywhere else
                    // returns the word to the bank (a plain click still
                    // returns it, through the release path below).
                    if let Some(Hit::WordBankBlank(blank)) = &hit
                        && !self.base_clicks_prevented
                        && slide_pos.x.is_finite()
                        && slide_pos.y.is_finite()
                        && let Some(item) = items.iter().rev().find(|it| {
                            !it.is_state_extra
                                && matches!(&it.hit, Hit::WordBankBlank(b) if b == blank)
                        })
                        && let Visual::WordBankBlank {
                            bank_word: Some(bank),
                            ..
                        } = &item.visual
                    {
                        self.drag = Some(ItemDrag {
                            item: word_bank_blank_drag_id(*blank, *bank),
                            origin: item.rect,
                            press: slide_pos,
                            current: slide_pos,
                            is_draggable_object: false,
                            targets: Vec::new(),
                            bounds: self.slide_bounds,
                            over_target: None,
                            scaled_pad: egui::Vec2::ZERO,
                        });
                    }
                    if let Some(Hit::Object(id)) = &hit
                        && slide_pos.x.is_finite()
                        && slide_pos.y.is_finite()
                        && let Some((_, targets)) =
                            self.draggable_specs.iter().find(|(obj_id, _)| obj_id == id)
                        && let Some(item) = items.iter().rev().find(|it| {
                            !it.is_state_extra
                                && matches!(&it.hit, Hit::Object(hit_id) if hit_id == id)
                        })
                    {
                        let origin = drag_origin(id, item);
                        let scaled_pad = player
                            .and_then(|p| p.object_scaled_bounds(id))
                            .and_then(|sb| crate::compose::validate_frame(&sb))
                            .map_or(egui::Vec2::ZERO, |sb| {
                                (sb.size() * drawn_scale(id) - origin.size()) * 0.5
                            });
                        self.drag = Some(ItemDrag {
                            item: id.clone(),
                            origin,
                            press: slide_pos,
                            current: slide_pos,
                            is_draggable_object: true,
                            targets: targets.clone(),
                            bounds: phone
                                .as_ref()
                                .and_then(|phone| phone.block_of(id))
                                .or(self.slide_bounds),
                            over_target: None,
                            scaled_pad,
                        });
                    }
                    if let Some(Hit::Object(id)) = &hit
                        && slide_pos.x.is_finite()
                        && slide_pos.y.is_finite()
                        && let Some(item) = items.iter().rev().find(|it| {
                            !it.is_state_extra
                                && matches!(&it.hit, Hit::Object(hit_id) if hit_id == id)
                        })
                        && matches!(item.visual, Visual::Slider { .. } | Visual::Dial { .. })
                        && let Some(Value::Number(number)) = input_value_at(item, slide_pos)
                    {
                        let (last, grab_offset) =
                            if let Some(grab) = slider_grab(item, slide_pos, t) {
                                grab
                            } else {
                                out.push(Input::SetInputValue {
                                    object: id.clone(),
                                    value: Value::Number(number),
                                });
                                (number, egui::Vec2::ZERO)
                            };
                        self.value_drag = Some(ValueDrag {
                            object: id.clone(),
                            last,
                            grab_offset,
                        });
                    }
                    let starts_control = match &hit {
                        Some(Hit::DragItem(_))
                        | Some(Hit::WordBankWord(_))
                        | Some(Hit::WordBankBlank(_))
                        | Some(Hit::Choice(_))
                        | Some(Hit::SequenceMove { .. }) => true,
                        Some(Hit::Object(id)) => items.iter().rev().any(|item| {
                            !item.is_state_extra
                                && matches!(&item.hit, Hit::Object(hit_id) if hit_id == id)
                                && matches!(
                                    item.visual,
                                    Visual::Slider { .. }
                                        | Visual::Dial { .. }
                                        | Visual::TextEntry { .. }
                                )
                        }),
                        _ => false,
                    };
                    if !starts_control
                        && slide_pos.x.is_finite()
                        && slide_pos.y.is_finite()
                        && let Some((panel, offset, content, viewport, thumb)) =
                            panel_at(items, slide_pos)
                    {
                        let on_thumb = thumb.is_some_and(|thumb| thumb.contains(slide_pos));
                        let drawn = drawn_scale(&panel);
                        let viewport = viewport / drawn;
                        let max_offset = (content - viewport).max(0.0);
                        let thumb_travel = thumb.map_or(viewport.max(1.0), |thumb| {
                            (viewport - thumb.height() / drawn).max(1.0)
                        });
                        let ratio = if on_thumb {
                            (max_offset / thumb_travel).max(0.0) / drawn
                        } else {
                            1.0 / drawn
                        };
                        self.panel_drag = Some(PanelDrag {
                            object: panel.to_owned(),
                            start_offset: offset,
                            start: slide_pos,
                            viewport,
                            content_height: content,
                            on_thumb,
                            ratio,
                            moved: false,
                        });
                    }
                } else {
                    let was_pressed = self.pressed.take();
                    let was_pressed_none = was_pressed.is_none();
                    let was_pressed_on_slide = std::mem::take(&mut self.pressed_on_slide);
                    let had_drag = self.drag.is_some() || self.value_drag.is_some();
                    let panel_moved = self.panel_drag.take().is_some_and(|drag| drag.moved);
                    let background_click = self.markers_open && was_pressed_none && hit.is_none();
                    if let Some(drag) = self.drag.take() {
                        let is_draggable = drag.is_draggable_object;
                        let moved = (drag.current - drag.press).length() > 3.0;
                        if is_draggable && !moved {
                            // A press on a draggable object with <= 3 px movement stays an ordinary click.
                            if drag.over_target.is_some() {
                                out.push(Input::DragOver {
                                    item: drag.item.clone(),
                                    target: None,
                                });
                            }
                            if self.was_long_press()
                                && player.is_some_and(|p| p.listens_for_right_click(&drag.item))
                            {
                                self.double_click.reset();
                                out.push(Input::RightClick { object: drag.item });
                                return;
                            }
                            let slide_pos = t.to_slide_pos(*pos);
                            let is_double = self.has_double_click_triggers
                                && self.double_click.record_click_secs(
                                    &drag.item,
                                    slide_pos.x,
                                    slide_pos.y,
                                    self.current_time_s,
                                );
                            out.push(Input::Click {
                                object: drag.item.clone(),
                            });
                            if is_double {
                                out.push(Input::DoubleClick { object: drag.item });
                            }
                        } else if is_draggable {
                            self.double_click.reset();
                            let mut drag = drag;
                            let slide_pos = t.to_slide_pos(*pos);
                            if slide_pos.x.is_finite() && slide_pos.y.is_finite() {
                                drag.current = slide_pos;
                                clamp_draggable(&mut drag);
                            }
                            let delta = drag.current - drag.press;
                            let new_min = drag.origin.min + delta;
                            if new_min.x.is_finite() && new_min.y.is_finite() {
                                out.push(Input::ObjectDropped {
                                    object: drag.item,
                                    x: new_min.x,
                                    y: new_min.y,
                                });
                            } else if drag.over_target.is_some() {
                                out.push(Input::DragOver {
                                    item: drag.item,
                                    target: None,
                                });
                            }
                        } else if let Some(bank) = parse_word_bank_drag(&drag.item) {
                            self.double_click.reset();
                            // The release position is the latest word: a
                            // final move may arrive only with the release,
                            // so refresh `current` before measuring.
                            let mut drag = drag;
                            let slide_pos = t.to_slide_pos(*pos);
                            if slide_pos.x.is_finite() && slide_pos.y.is_finite() {
                                drag.current = slide_pos;
                                clamp_draggable(&mut drag);
                            }
                            let moved = (drag.current - drag.press).length() > 3.0;
                            if moved {
                                self.word_bank_pick = None;
                                // Drop on the blank under the chip's centre.
                                let delta = drag.current - drag.press;
                                let centre = drag.origin.translate(delta).center();
                                let outside = !t.slide_rect().contains(*pos) || covered(*pos);
                                if !outside
                                    && slide_pos.x.is_finite()
                                    && slide_pos.y.is_finite()
                                    && let Some(blank) =
                                        items.iter().rev().find_map(|item| match &item.hit {
                                            Hit::WordBankBlank(blank)
                                                if crate::compose::item_hit_test(item, centre) =>
                                            {
                                                Some(*blank)
                                            }
                                            _ => None,
                                        })
                                {
                                    out.push(Input::WordBankPlaced {
                                        blank,
                                        word: Some(bank),
                                    });
                                }
                            } else if self.word_bank_pick == Some(bank) {
                                self.word_bank_pick = None;
                            } else {
                                self.word_bank_pick = Some(bank);
                            }
                        } else if let Some((source_blank, bank)) =
                            parse_word_bank_blank_drag(&drag.item)
                        {
                            self.double_click.reset();
                            let mut drag = drag;
                            let slide_pos = t.to_slide_pos(*pos);
                            if slide_pos.x.is_finite() && slide_pos.y.is_finite() {
                                drag.current = slide_pos;
                                clamp_draggable(&mut drag);
                            }
                            let moved = (drag.current - drag.press).length() > 3.0;
                            if moved {
                                self.word_bank_pick = None;
                                let delta = drag.current - drag.press;
                                let centre = drag.origin.translate(delta).center();
                                let outside = !t.slide_rect().contains(*pos) || covered(*pos);
                                let target = if outside
                                    || !slide_pos.x.is_finite()
                                    || !slide_pos.y.is_finite()
                                {
                                    None
                                } else {
                                    items.iter().rev().find_map(|item| match &item.hit {
                                        Hit::WordBankBlank(blank)
                                            if crate::compose::item_hit_test(item, centre) =>
                                        {
                                            Some(*blank)
                                        }
                                        _ => None,
                                    })
                                };
                                match target {
                                    Some(target_blank) if target_blank != source_blank => {
                                        out.push(Input::WordBankPlaced {
                                            blank: target_blank,
                                            word: Some(bank),
                                        });
                                    }
                                    Some(_) => {}
                                    None => {
                                        out.push(Input::WordBankPlaced {
                                            blank: source_blank,
                                            word: None,
                                        });
                                    }
                                }
                            } else if !self.base_clicks_prevented {
                                // A click on the filled blank, as before:
                                // place a picked-up word, else return its word.
                                if let Some(word) = self.word_bank_pick.take() {
                                    out.push(Input::WordBankPlaced {
                                        blank: source_blank,
                                        word: Some(word),
                                    });
                                } else {
                                    out.push(Input::WordBankPlaced {
                                        blank: source_blank,
                                        word: None,
                                    });
                                }
                            }
                        } else if !moved
                            && self.was_long_press()
                            && player.is_some_and(|p| p.listens_for_right_click(&drag.item))
                        {
                            // A finger that rests on a drag item without moving it.
                            self.double_click.reset();
                            if drag.over_target.is_some() {
                                out.push(Input::DragOver {
                                    item: drag.item.clone(),
                                    target: None,
                                });
                            }
                            out.push(Input::RightClick { object: drag.item });
                        } else {
                            self.double_click.reset();
                            emit_drag_drop(drag, *pos, t, items, &self.drop_targets, covered, out);
                        }
                    } else if let Some(value_drag) = self.value_drag.take() {
                        self.double_click.reset();
                        // A slider or dial owns the gesture; no click follows.
                        if player.is_some_and(|p| p.listens_for_release(&value_drag.object)) {
                            out.push(Input::InputReleased {
                                object: value_drag.object,
                            });
                        }
                    } else if panel_moved {
                        self.double_click.reset();
                        // A panel drag owns the gesture; no click follows.
                    } else if let Some(pressed_hit) = was_pressed
                        && hit == Some(pressed_hit.clone())
                    {
                        match pressed_hit {
                            Hit::Object(object) => {
                                let item = items.iter().rev().find(|it| {
                                    !it.is_state_extra
                                        && matches!(&it.hit, Hit::Object(hit_id) if hit_id == &object)
                                });
                                let input = item
                                    .and_then(|item| input_value_at(item, t.to_slide_pos(*pos)));
                                match input {
                                    Some(value) => {
                                        self.double_click.reset();
                                        out.push(Input::SetInputValue { object, value });
                                    }
                                    // A text field takes typing, not a click trigger.
                                    None if item.is_some_and(|item| {
                                        matches!(item.visual, Visual::TextEntry { .. })
                                    }) =>
                                    {
                                        self.double_click.reset();
                                    }
                                    None if item.is_some_and(|item| {
                                        matches!(item.visual, Visual::Marker { .. })
                                    }) =>
                                    {
                                        self.double_click.reset();
                                        out.push(Input::MarkerToggled { object });
                                    }
                                    None if self.was_long_press()
                                        && player.is_some_and(|p| {
                                            p.listens_for_right_click(&object)
                                        }) =>
                                    {
                                        self.double_click.reset();
                                        out.push(Input::RightClick { object });
                                    }
                                    None => {
                                        let slide_pos = t.to_slide_pos(*pos);
                                        let is_double = self.has_double_click_triggers
                                            && self.double_click.record_click_secs(
                                                &object,
                                                slide_pos.x,
                                                slide_pos.y,
                                                self.current_time_s,
                                            );
                                        out.push(Input::Click {
                                            object: object.clone(),
                                        });
                                        if is_double {
                                            out.push(Input::DoubleClick { object });
                                        }
                                    }
                                }
                            }
                            Hit::TextLink { object, link } => {
                                self.double_click.reset();
                                out.push(Input::LinkClicked { object, link });
                            }
                            Hit::Choice(choice) => {
                                self.double_click.reset();
                                out.push(Input::SelectChoice { choice });
                            }
                            Hit::SequenceMove { choice, to } => {
                                self.double_click.reset();
                                out.push(Input::SequenceMoved { choice, to });
                            }
                            Hit::HotspotImage => {
                                self.double_click.reset();
                                let slide_pos = t.to_slide_pos(*pos);
                                if slide_pos.x.is_finite() && slide_pos.y.is_finite() {
                                    out.push(Input::HotspotClicked {
                                        x: slide_pos.x,
                                        y: slide_pos.y,
                                    });
                                }
                            }
                            Hit::WordBankBlank(blank) => {
                                if !self.base_clicks_prevented {
                                    if let Some(word) = self.word_bank_pick.take() {
                                        out.push(Input::WordBankPlaced {
                                            blank,
                                            word: Some(word),
                                        });
                                    } else {
                                        let filled = items.iter().rev().any(|item| {
                                            matches!(&item.visual, Visual::WordBankBlank { blank: b, word: Some(_), .. } if *b == blank)
                                        });
                                        if filled {
                                            out.push(Input::WordBankPlaced { blank, word: None });
                                        }
                                    }
                                }
                            }
                            Hit::WordBankWord(bank) => {
                                if !self.base_clicks_prevented {
                                    if self.word_bank_pick == Some(bank) {
                                        self.word_bank_pick = None;
                                    } else {
                                        self.word_bank_pick = Some(bank);
                                    }
                                }
                            }
                            Hit::DragItem(_) | Hit::QuestionChrome(_) | Hit::None => {}
                        }
                    }
                    if background_click {
                        out.push(Input::MarkersClosed);
                    }
                    if was_pressed_on_slide
                        && !had_drag
                        && was_pressed_none
                        && hit.is_none()
                        && !panel_moved
                        && t.slide_rect().contains(*pos)
                        && !covered(*pos)
                    {
                        self.double_click.reset();
                        if self.has_click_outside_triggers {
                            out.push(Input::SlideBackgroundClick);
                        }
                    }
                }
            }
            Event::Key {
                key: egui::Key::Escape,
                pressed: true,
                ..
            } => {
                self.cancel_drag(out);
                self.pressed = None;
                self.pressed_on_slide = false;
                self.double_click.reset();
                self.word_bank_pick = None;
            }
            Event::PointerGone => {
                self.last_pointer = None;
                if let Some(Hit::Object(old)) = self.hovered.take()
                    && self.keyboard_hover.as_deref() != Some(old.as_str())
                {
                    out.push(Input::HoverEnd { object: old });
                }
                self.hovered = None;
                self.pressed = None;
                self.pressed_on_slide = false;
                self.double_click.reset();
                self.cancel_drag(out);
                self.value_drag = None;
                self.panel_drag = None;
            }
            _ => {}
        }
    }

    // Touch and synthesized pointer events may arrive in either order in one frame.
    fn track_question_hover(
        &mut self,
        events: &[Event],
        t: &SlideTransform,
        items: &[DrawItem],
        covered: &dyn Fn(Pos2) -> bool,
    ) {
        let mut touch_frame = false;
        for event in events {
            if let Event::Touch { phase, .. } = event {
                touch_frame = true;
                self.touch_active =
                    matches!(phase, egui::TouchPhase::Start | egui::TouchPhase::Move);
                self.last_pointer_was_touch = true;
            }
        }
        if !touch_frame
            && !self.touch_active
            && events.iter().any(|e| matches!(e, Event::PointerMoved(_)))
        {
            self.last_pointer_was_touch = false;
        }
        if self.base_clicks_prevented {
            self.hovered_question = None;
            self.pressed_question = None;
            return;
        }
        let is_answer = |hit: &Hit| match hit {
            Hit::Choice(_)
            | Hit::SequenceMove { .. }
            | Hit::WordBankBlank(_)
            | Hit::WordBankWord(_) => true,
            Hit::QuestionChrome(_) => items.iter().any(|item| {
                &item.hit == hit
                    && matches!(item.visual,
                    Visual::FillIn { state, .. } | Visual::MatchRow { state, .. } if !state.locked)
            }),
            _ => false,
        };
        self.hovered_question = self
            .last_pointer
            .filter(|p| !self.last_pointer_was_touch && t.slide_rect().contains(*p) && !covered(*p))
            .and_then(|p| hit_test(items, t.to_slide_pos(p)))
            .filter(is_answer);
        self.pressed_question = if self.last_pointer_was_touch && !self.touch_active {
            None
        } else {
            self.pressed.as_ref().filter(|hit| is_answer(hit)).cloned()
        };
    }

    /// Process a batch of egui events and return the resulting runtime inputs in event order.
    pub fn handle_events(
        &mut self,
        events: &[Event],
        t: &SlideTransform,
        items: &[DrawItem],
        covered: &dyn Fn(Pos2) -> bool,
    ) -> Vec<Input> {
        let mut out = Vec::new();
        for event in events {
            self.handle_event(event, t, items, covered, &mut out);
        }
        self.track_question_hover(events, t, items, covered);
        out
    }

    /// Returns the presentational highlight for painting.
    #[must_use]
    pub fn highlight(&self) -> Highlight {
        Highlight {
            hovered: self.hovered.clone(),
            pressed: self.pressed.clone(),
        }
    }
}

/// Whether a scrolling panel or text box is at `slide_pos`.
pub(crate) fn panel_under(items: &[DrawItem], slide_pos: Pos2) -> bool {
    panel_at(items, slide_pos).is_some()
}

/// The topmost scrolling panel or scrolling text under `slide_pos`, with its state.
fn panel_at(items: &[DrawItem], slide_pos: Pos2) -> Option<(String, f32, f32, f32, Option<Rect>)> {
    if !slide_pos.x.is_finite() || !slide_pos.y.is_finite() {
        return None;
    }
    for item in items.iter().rev() {
        if matches!(item.visual, Visual::DialogScrim { .. }) && item.opacity > 0.0 {
            return None;
        }
        let (content_height, offset, thumb) = match &item.visual {
            Visual::ScrollPanel {
                content_height,
                offset,
                thumb,
                ..
            } => (*content_height, *offset, *thumb),
            Visual::Text { .. } => match crate::text_scroll::scrolled_measured(item) {
                Some(text) => (text.content_height, text.offset, text.thumb),
                None => continue,
            },
            _ => continue,
        };
        if !item.rect.contains(slide_pos)
            || item.clip_rect.is_some_and(|clip| !clip.contains(slide_pos))
        {
            continue;
        }
        let Hit::Object(id) = &item.hit else {
            continue;
        };
        return Some((
            id.clone(),
            offset,
            content_height,
            item.rect.height(),
            thumb,
        ));
    }
    None
}

/// Pressing the thumb captures it without writing to the bound variable.
fn slider_grab(item: &DrawItem, slide_pos: Pos2, t: &SlideTransform) -> Option<(f64, egui::Vec2)> {
    let Visual::Slider {
        value,
        min,
        max,
        orientation,
        handle_size,
        ..
    } = &item.visual
    else {
        return None;
    };
    let fraction = paint::value_fraction(*value, *min, *max);
    let center = paint::slider_thumb_center(item.rect, *orientation, fraction);
    let offset = crate::compose::item_local_point(item, slide_pos) - center;
    // Match the minimum screen radius used when painting at small scales.
    let radius = paint::slider_thumb_radius(t.to_screen_rect(item.rect), *handle_size, t.scale())
        / t.scale();
    (offset.length() <= radius).then_some((*value, offset))
}

/// Value under the pointer when no thumb offset is held.
fn input_value_at(item: &DrawItem, slide_pos: Pos2) -> Option<Value> {
    input_value_with_offset(item, slide_pos, egui::Vec2::ZERO)
}

fn input_value_with_offset(item: &DrawItem, slide_pos: Pos2, offset: egui::Vec2) -> Option<Value> {
    if !slide_pos.x.is_finite() || !slide_pos.y.is_finite() {
        return None;
    }
    // The control is painted rotated and flipped, so measure along its own axes.
    let slide_pos = crate::compose::item_local_point(item, slide_pos) - offset;
    match &item.visual {
        Visual::Slider {
            min,
            max,
            step,
            orientation,
            value,
            ..
        } => {
            let track = paint::slider_track_rect(item.rect, *orientation);
            let (distance, length) = match orientation {
                Orientation::Horizontal => (slide_pos.x - track.left(), track.width()),
                Orientation::Vertical => (track.bottom() - slide_pos.y, track.height()),
            };
            if length <= 0.0 {
                return Some(Value::Number(*value));
            }
            let fraction = (distance / length).clamp(0.0, 1.0);
            let raw = min + f64::from(fraction) * (max - min);
            Some(Value::Number(coursecraft_course::snap_to_step(
                *min, *max, *step, raw,
            )))
        }
        Visual::Dial {
            min,
            max,
            step,
            start_angle,
            end_angle,
            ..
        } => {
            let center = item.rect.center();
            let dx = slide_pos.x - center.x;
            let dy = slide_pos.y - center.y;
            if !dx.is_finite() || !dy.is_finite() || (dx == 0.0 && dy == 0.0) {
                return None;
            }
            let degrees = f64::from(dx.atan2(-dy).to_degrees());
            let start = f64::from(*start_angle);
            let span = (f64::from(*end_angle) - start).max(f64::EPSILON);
            let relative = (degrees - start).rem_euclid(360.0);
            let fraction = if relative > span {
                if relative - span < 360.0 - relative {
                    1.0
                } else {
                    0.0
                }
            } else {
                (relative / span).clamp(0.0, 1.0)
            };
            let raw = min + fraction * (max - min);
            Some(Value::Number(coursecraft_course::snap_to_step(
                *min, *max, *step, raw,
            )))
        }
        Visual::Checkbox { checked, .. } => Some(Value::Bool(!checked)),
        Visual::RadioGroup { options } => {
            if options.is_empty() || item.rect.height() <= 0.0 {
                return None;
            }
            #[allow(clippy::cast_precision_loss)]
            let count = options.len() as f32;
            let row = coursecraft_course::safe_clamp(
                ((slide_pos.y - item.rect.top()) / item.rect.height() * count).floor(),
                0.0,
                count - 1.0,
            );
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let index = row as usize;
            options
                .get(index)
                .map(|(_, value, _)| Value::Text(value.clone()))
        }
        _ => None,
    }
}

fn emit_drag_drop(
    drag: ItemDrag,
    screen_pos: Pos2,
    t: &SlideTransform,
    items: &[DrawItem],
    targets: &[String],
    covered: &dyn Fn(Pos2) -> bool,
    out: &mut Vec<Input>,
) {
    let slide_pos = t.to_slide_pos(screen_pos);
    let current = if slide_pos.x.is_finite() && slide_pos.y.is_finite() {
        slide_pos
    } else {
        drag.current
    };
    let delta = current - drag.press;
    let new_min = drag.origin.min + delta;
    if !new_min.x.is_finite() || !new_min.y.is_finite() {
        if drag.over_target.is_some() {
            out.push(Input::DragOver {
                item: drag.item,
                target: None,
            });
        }
        return;
    }
    let centre = drag.origin.translate(delta).center();
    let outside = !t.slide_rect().contains(screen_pos) || covered(screen_pos);
    let target = if outside {
        None
    } else {
        top_drop_target(items, targets, centre).map(|item| match &item.hit {
            Hit::Object(id) => id.clone(),
            _ => String::new(),
        })
    };
    let target = target.filter(|id| !id.is_empty());
    out.push(Input::DragDropped {
        item: drag.item,
        target,
        x: new_min.x,
        y: new_min.y,
    });
}

fn drag_over_target(
    drag: &ItemDrag,
    screen_pos: Pos2,
    t: &SlideTransform,
    items: &[DrawItem],
    drop_targets: &[String],
    covered: &dyn Fn(Pos2) -> bool,
) -> Option<String> {
    if parse_word_bank_drag(&drag.item).is_some()
        || parse_word_bank_blank_drag(&drag.item).is_some()
    {
        return None;
    }
    if !t.slide_rect().contains(screen_pos) || covered(screen_pos) {
        return None;
    }
    let delta = drag.current - drag.press;
    let centre = drag.origin.translate(delta).center();
    if !centre.x.is_finite() || !centre.y.is_finite() {
        return None;
    }
    if drag.is_draggable_object {
        if delta.length() <= 3.0 {
            return None;
        }
        let items = live_items(items);
        for target_id in &drag.targets {
            if target_id == &drag.item {
                continue;
            }
            if items.iter().any(|item| {
                !item.is_state_extra
                    && matches!(&item.hit, Hit::Object(id) if id == target_id)
                    && crate::compose::item_hit_test(item, centre)
            }) {
                return Some(target_id.clone());
            }
        }
        return None;
    }
    top_drop_target(items, drop_targets, centre).and_then(|item| match &item.hit {
        Hit::Object(id) if !id.is_empty() => Some(id.clone()),
        _ => None,
    })
}

fn top_drop_target<'a>(
    items: &'a [DrawItem],
    targets: &[String],
    centre: Pos2,
) -> Option<&'a DrawItem> {
    if !centre.x.is_finite() || !centre.y.is_finite() {
        return None;
    }
    live_items(items).iter().rev().find(|item| {
        matches!(&item.hit, Hit::Object(id) if targets.iter().any(|target| target == id))
            && crate::compose::item_hit_test(item, centre)
    })
}

/// Keep a draggable object's translated rect inside the slide.
fn clamp_draggable(drag: &mut ItemDrag) {
    if !drag.is_draggable_object {
        return;
    }
    let Some(bounds) = drag.bounds else {
        return;
    };
    if !bounds.is_finite() {
        return;
    }
    let delta = drag.current - drag.press;
    if !delta.x.is_finite() || !delta.y.is_finite() {
        return;
    }
    let size = drag.origin.size();
    let vis_size = (size + drag.scaled_pad * 2.0).max(egui::Vec2::ZERO);
    let max_x = (bounds.right() - vis_size.x).max(bounds.left());
    let max_y = (bounds.bottom() - vis_size.y).max(bounds.top());
    let mut vis_min = (drag.origin.min - drag.scaled_pad) + delta;
    vis_min.x = coursecraft_course::safe_clamp(vis_min.x, bounds.left(), max_x);
    vis_min.y = coursecraft_course::safe_clamp(vis_min.y, bounds.top(), max_y);
    let new_min = vis_min + drag.scaled_pad;
    drag.current = drag.press + (new_min - drag.origin.min);
}

/// Draw items with the dragged item lifted to the top and translated by the gesture.
fn lifted_items(items: &[DrawItem], drag: &ItemDrag) -> Vec<DrawItem> {
    let delta = drag.current - drag.press;
    if !delta.x.is_finite() || !delta.y.is_finite() {
        return items.to_vec();
    }
    if drag.is_draggable_object && delta.length() <= 3.0 {
        // Below the drag threshold the object has not moved.
        return items.to_vec();
    }
    let mut out = Vec::with_capacity(items.len());
    let mut lifted = Vec::new();
    for item in items {
        let is_target_item = if drag.is_draggable_object {
            matches!(&item.hit, Hit::Object(id) if id == &drag.item)
        } else {
            matches!(&item.hit, Hit::DragItem(id) if id == &drag.item)
                || matches!(&item.hit, Hit::WordBankWord(bank)
                    if parse_word_bank_drag(&drag.item) == Some(*bank))
                || matches!(&item.hit, Hit::WordBankBlank(blank)
                    if parse_word_bank_blank_drag(&drag.item).map(|(source, _)| source)
                        == Some(*blank))
        };
        if is_target_item {
            let mut copy = item.clone();
            copy.rect = copy.rect.translate(delta);
            if let Some(mask) = &mut copy.anim.mask {
                mask.frame = mask.frame.translate(delta);
            }
            lifted.push(copy);
        } else {
            out.push(item.clone());
        }
    }
    out.extend(lifted);
    out
}

fn open_drop_targets(player: &Player<'_>) -> Vec<String> {
    let Some(slide) = player.current_slide() else {
        return Vec::new();
    };
    if player.base_clicks_prevented() {
        return Vec::new();
    }
    let Some(question) = slide.question.as_ref() else {
        return Vec::new();
    };
    if question.kind != QuestionKind::DragDrop {
        return Vec::new();
    }
    let answered = player.state().answers.get(&slide.id).is_some_and(|answer| {
        answer.correct || (question.attempts != 0 && answer.attempts >= question.attempts)
    });
    if answered || player.question_closed() {
        Vec::new()
    } else {
        question
            .drop_targets
            .iter()
            .filter(|id| player.object_is_live(id))
            .cloned()
            .collect()
    }
}

fn open_draggable_specs(player: &Player<'_>) -> Vec<(String, Vec<String>)> {
    let Some(slide) = player.current_slide() else {
        return Vec::new();
    };
    let mut specs = Vec::new();
    // A disabled or hidden object, or a base object under a modal layer, cannot be picked up.
    let blocked =
        |id: &str| is_object_disabled_or_hidden(player, id) || blocked_by_modal_layer(player, id);
    for object in &slide.objects {
        if let Some(drag) = &object.drag
            && !blocked(&object.id)
        {
            let targets = drag
                .targets
                .iter()
                .filter(|target| target.as_str() != object.id.as_str())
                .cloned()
                .collect();
            specs.push((object.id.clone(), targets));
        }
    }
    for layer_id in &player.state().visible_layers {
        if let Some(layer) = slide.layers.iter().find(|l| &l.id == layer_id) {
            for object in &layer.objects {
                if let Some(drag) = &object.drag
                    && !blocked(&object.id)
                {
                    let targets = drag
                        .targets
                        .iter()
                        .filter(|target| target.as_str() != object.id.as_str())
                        .cloned()
                        .collect();
                    specs.push((object.id.clone(), targets));
                }
            }
        }
    }
    specs
}

#[derive(Debug, Clone, PartialEq)]
struct ActiveTransition {
    transition: Transition,
    start_time: f64,
    prev_items: Vec<DrawItem>,
    prev_bg: Option<Color>,
}

/// Slide-content occlusion computed for one DOM-overlaid video or web object.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SlideOverlayOcclusion {
    /// True when a visible `DialogScrim` sits in front of this object.
    pub covered_by_dialog: bool,
    /// Screen-space drawn bounds of slide content sitting in front of this object.
    pub cutouts: Vec<Rect>,
}

/// Computes per-object slide-content occlusion in draw order for every visible
/// inline video (`new_window: false`) and web object in `display`.
#[must_use]
pub fn compute_slide_overlay_occlusions(
    t: &SlideTransform,
    display: &[DrawItem],
    drop_outline: Option<Rect>,
) -> std::collections::BTreeMap<String, SlideOverlayOcclusion> {
    let mut out = std::collections::BTreeMap::new();
    if !display.iter().any(|item| {
        !item.is_state_extra
            && matches!(
                item.visual,
                Visual::Video {
                    new_window: false,
                    ..
                } | Visual::Web { .. }
            )
    }) {
        return out;
    }
    let slide_rect = t.slide_rect();
    let mut scratch = Vec::new();
    for (idx, target) in display.iter().enumerate() {
        if target.is_state_extra {
            continue;
        }
        let Hit::Object(id) = &target.hit else {
            continue;
        };
        if !matches!(
            target.visual,
            Visual::Video {
                new_window: false,
                ..
            } | Visual::Web { .. }
        ) {
            continue;
        }
        let Some(geom) = crate::compose::overlay_screen_geometry(t, target) else {
            continue;
        };
        let [sbx, sby, sbw, sbh] = geom.screen_bounds();
        let [vx, vy, vw, vh] = geom.visible_clip;
        let vis_rect = Rect::from_min_size(Pos2::new(vx, vy), egui::vec2(vw, vh));
        let target_rect = Rect::from_min_size(Pos2::new(sbx, sby), egui::vec2(sbw, sbh))
            .intersect(slide_rect)
            .intersect(vis_rect);
        if !target_rect.is_finite() || !target_rect.is_positive() {
            continue;
        }
        let covered_by_dialog = display[idx + 1..]
            .iter()
            .any(|above| above.opacity > 0.0 && matches!(above.visual, Visual::DialogScrim { .. }));
        if covered_by_dialog {
            out.insert(
                id.clone(),
                SlideOverlayOcclusion {
                    covered_by_dialog: true,
                    cutouts: Vec::new(),
                },
            );
            continue;
        }
        let mut cutouts = Vec::new();
        for above in &display[idx + 1..] {
            scratch.clear();
            crate::paint::item_drawn_screen_rects(t, above, &mut scratch);
            for &r in &scratch {
                if r.intersects(target_rect) {
                    cutouts.push(r);
                }
            }
        }
        if let Some(drop_rect) = drop_outline {
            let pad = (2.0 * t.scale()).max(1.0);
            let drop_screen = t
                .to_screen_rect(drop_rect)
                .expand(pad)
                .intersect(slide_rect);
            if drop_screen.is_finite()
                && drop_screen.is_positive()
                && drop_screen.intersects(target_rect)
            {
                cutouts.push(drop_screen);
            }
        }
        out.insert(
            id.clone(),
            SlideOverlayOcclusion {
                covered_by_dialog: false,
                cutouts,
            },
        );
    }
    out
}

/// Slide view widget holding presentational hover and pressed states.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SlideView {
    pub(crate) question_focus: Option<crate::focus::FocusTarget>,
    pointer: PointerState,
    last_transform: Option<SlideTransform>,
    last_items: Vec<DrawItem>,
    current_slide_id: Option<String>,
    active_transition: Option<ActiveTransition>,
    last_bg: Option<Color>,
    /// Id of the base slide while a lightbox is open, so closing it is not a slide change.
    lightbox_base_slide_id: Option<String>,
    /// Base slide items frozen under an open lightbox.
    lightbox_base_items: Vec<DrawItem>,
    lightbox_base_bg: Option<Color>,
    /// Screen rect of the lightbox box, and the transform inside it.
    lightbox_box: Option<Rect>,
    lightbox_transform: Option<SlideTransform>,
    /// When the current lightbox started opening, for the backdrop fade.
    lightbox_opened_at: Option<f64>,
    /// The last object a pointer press sent `click` for, for focus return.
    last_clicked_object: Option<String>,
    /// Object whose hover the keyboard focus currently holds.
    keyboard_hover: Option<String>,
    /// Keyboard drag gesture to paint, if one is held.
    keyboard_drag: Option<crate::focus::KeyboardDragVisual>,
    /// Word bank word picked up by keyboard, to paint picked up.
    keyboard_word_bank_pick: Option<usize>,
    /// Text-entry buffers keyed by `(slide_id, object_id)`, so a field keeps what the learner typed until commit without leaking across slides.
    text_buffers: std::collections::BTreeMap<(String, String), String>,
    /// The slide entry over which the question about a restart shows.
    restart_asked_on: Option<u64>,
    /// Player preference: no marker pulse or other motion.
    reduced_motion: bool,
    /// Objects easing between state looks (M87 S3).
    state_tweens: std::cell::RefCell<coursecraft_logic::state_tween::StateTweens>,
    /// The published web player sets the CSS cursor itself (its canvas
    /// cursor supports a picture `url()`), so the view leaves a custom
    /// picture cursor to CSS instead of drawing it. Off in the native
    /// player and the editor Preview, which draw the picture here.
    web_css_cursor: bool,
    /// The cursor resolved for the pointer in the most recent frame, when
    /// it is over the slide. The web player reads it to set its CSS cursor.
    last_resolved_cursor: Option<crate::cursor::ResolvedCursor>,
    /// Per-video control bars visible in the most recent frame.
    last_video_bars: Vec<crate::video_controls::VideoBarView>,
    /// External hover state for a video (e.g. web DOM overlay bar).
    external_hovered_video: Option<String>,
    /// Currently focused per-video control bar button/slider, if any.
    focused_video_control: Option<(String, crate::video_controls::VideoControlKind)>,
    /// Object whose seek bar is currently being dragged by the pointer.
    video_seek_drag: Option<String>,
    /// True in the published web player where `<video>` and `<iframe>` sit in DOM overlays.
    web_dom_overlays: bool,
    /// Per-object slide-content occlusion from the most recent frame.
    last_overlay_occlusion: std::collections::BTreeMap<String, SlideOverlayOcclusion>,
    /// Whether host chrome owns the slide pointer (placing a review pin).
    pointer_blocked: bool,
    /// The slide as a column on a phone.
    phone: PhoneColumn,
    /// Where the base slide stands under a lightbox that opened over its column, the rect of
    /// the view for that, and the window the column was laid out in.
    lightbox_base_transform: Option<(SlideTransform, Rect, Size)>,
}

impl SlideView {
    /// Show the slide as a scrolling column that fills the view, or whole (`None`).
    pub fn set_phone_window(&mut self, window: Option<PhoneWindow>) {
        self.phone.set_window(window);
    }

    /// The column of the most recent frame, when the slide showed as one.
    #[must_use]
    pub fn phone_stage(&self) -> Option<&PhoneStage> {
        self.phone.stage().map(Arc::as_ref)
    }

    /// The same, to keep.
    pub(crate) fn shared_phone_stage(&self) -> Option<Arc<PhoneStage>> {
        self.phone.stage().cloned()
    }

    /// Scroll the column so that `rect`, a place of the most recent frame in slide units,
    /// can be seen. `object` is what stands there, if it is an object.
    pub fn reveal_in_column(&mut self, rect: Rect, object: Option<&str>) {
        self.phone.reveal(rect, object);
    }

    /// Create a new [`SlideView`] with no initial hovered or pressed items.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Make a new view behave as if it had just shown slide `id` as `items` over `bg`, so the
    /// first slide it presents plays its transition from there. Does nothing once the view has
    /// presented a slide.
    pub fn enter_from(&mut self, id: String, mut items: Vec<DrawItem>, bg: Option<Color>) {
        if self.current_slide_id.is_some() {
            return;
        }
        for item in &mut items {
            item.hit = Hit::None;
        }
        self.current_slide_id = Some(id);
        self.last_items = items;
        self.last_bg = bg;
    }

    /// Tell the pointer path which object the keyboard focus is hovering.
    ///
    /// Pointer hover stays separate, but neither path may send a duplicate
    /// `hover_start` or `hover_end` for the object the other is holding.
    pub fn set_keyboard_hover(&mut self, object: Option<&str>) {
        self.keyboard_hover = object.map(str::to_owned);
    }

    /// Tell the view about a keyboard drag so it lifts the item and outlines
    /// the current drop target exactly as the pointer path does.
    pub fn set_keyboard_drag(&mut self, drag: Option<crate::focus::KeyboardDragVisual>) {
        self.keyboard_drag = drag;
    }

    /// Whether the learner is holding an answer: dragging an item, or with a word picked up.
    /// Escape puts it back.
    #[must_use]
    pub fn holds_answer(&self) -> bool {
        self.pointer.drag.is_some()
            || self.pointer.word_bank_pick.is_some()
            || self.keyboard_drag.is_some()
            || self.keyboard_word_bank_pick.is_some()
    }

    /// Tell the view which word bank word the keyboard has picked up, so
    /// it paints picked up like a pointer-picked word.
    pub fn set_keyboard_word_bank_pick(&mut self, pick: Option<usize>) {
        self.keyboard_word_bank_pick = pick;
    }

    /// Give the slide pointer to host chrome (placing a review pin) or
    /// hand it back. While blocked, pointer events never reach slide
    /// objects and any gesture already under way is dropped.
    pub fn set_pointer_blocked(&mut self, blocked: bool) {
        self.pointer_blocked = blocked;
        self.pointer.pointer_blocked = blocked;
        if blocked {
            self.pointer.cancel_pointer_gesture();
        }
    }

    /// Drop any pointer gesture in progress without sending it to the
    /// course. Host chrome calls this when it took the click that ended
    /// the gesture (placing or picking a review pin).
    pub fn cancel_pointer_gesture(&mut self) {
        self.pointer.cancel_pointer_gesture();
    }

    /// Respect the player's reduced-motion preference: no marker pulse.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
    }

    /// Let the published web player own the cursor through CSS (see the
    /// field docs). Callers on native targets leave this off.
    pub fn set_web_css_cursor(&mut self, on: bool) {
        self.web_css_cursor = on;
    }

    /// The cursor resolved for the pointer over the slide in the most
    /// recent frame, if any slide cursor applies there.
    #[must_use]
    pub fn last_resolved_cursor(&self) -> Option<&crate::cursor::ResolvedCursor> {
        self.last_resolved_cursor.as_ref()
    }

    /// The object the pointer currently hovers, if any.
    #[must_use]
    pub fn hovered_object(&self) -> Option<&str> {
        match self.pointer.hovered.as_ref() {
            Some(Hit::Object(id)) => Some(id.as_str()),
            _ => None,
        }
    }

    /// The object whose activation most recently sent `Input::Click`, if any.
    /// Used to return focus to the opener when a lightbox closes.
    #[must_use]
    pub fn last_clicked_object(&self) -> Option<&str> {
        self.last_clicked_object.as_deref()
    }

    /// The screen rect of the open lightbox box, from the most recent frame.
    #[must_use]
    pub fn lightbox_box(&self) -> Option<Rect> {
        self.lightbox_box
    }

    /// The slide transform inside the open lightbox box.
    #[must_use]
    pub fn lightbox_transform(&self) -> Option<SlideTransform> {
        self.lightbox_transform
    }

    /// Forget a pointer hover on `object` after keyboard focus releases it, so
    /// the next pointer movement can report the hover again.
    pub fn release_keyboard_hover(&mut self, object: &str) {
        if self.hovered_object() == Some(object) {
            self.pointer.hovered = None;
        }
    }

    /// Return the [`SlideTransform`] computed in the most recent call to [`show`].
    #[must_use]
    pub fn last_transform(&self) -> Option<SlideTransform> {
        self.last_transform
    }

    /// Return the slide items composed in the most recent call to [`show`].
    #[must_use]
    pub fn last_items(&self) -> &[DrawItem] {
        &self.last_items
    }

    /// Per-video control bars visible in the most recent frame.
    #[must_use]
    pub fn last_video_bars(&self) -> &[crate::video_controls::VideoBarView] {
        &self.last_video_bars
    }

    /// Tell the view which video is hovered externally (e.g. by the web DOM overlay).
    pub fn set_external_hovered_video(&mut self, id: Option<String>) {
        self.external_hovered_video = id;
    }

    /// Tell the view whether web DOM overlays (`<video>`, `<iframe>`) are active.
    pub fn set_web_dom_overlays(&mut self, on: bool) {
        self.web_dom_overlays = on;
    }

    /// Slide-content occlusion computed for `object_id` in the most recent frame.
    #[must_use]
    pub fn slide_overlay_occlusion(&self, object_id: &str) -> Option<&SlideOverlayOcclusion> {
        self.last_overlay_occlusion.get(object_id)
    }

    /// Tell the view which per-video control bar element currently holds keyboard focus.
    pub fn set_focused_video_control(
        &mut self,
        focused: Option<(String, crate::video_controls::VideoControlKind)>,
    ) {
        self.focused_video_control = focused;
    }

    /// Whether a slide transition is still running.
    #[must_use]
    pub fn transition_active(&self) -> bool {
        self.active_transition.is_some()
    }

    /// The running transition's effect (tests).
    #[cfg(test)]
    pub(crate) fn active_transition_effect(&self) -> Option<coursecraft_course::TransitionEffect> {
        self.active_transition
            .as_ref()
            .map(|t| t.transition.effect.clone())
    }

    /// Present the slide view inside `ui`, painting the slide and returning pointer inputs.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        player: &Player<'_>,
        media: Option<(&mut MediaCache, &dyn MediaSource)>,
    ) -> Vec<Input> {
        self.show_covered(ui, player, media, &[])
    }

    /// Present the slide view while treating `covered_rects` as UI drawn above it.
    ///
    /// Clicks and hovers inside a covered rect do not reach slide objects. The
    /// player frame uses this for its floating strip and outline drawer.
    pub fn show_covered(
        &mut self,
        ui: &mut Ui,
        player: &Player<'_>,
        media: Option<(&mut MediaCache, &dyn MediaSource)>,
        covered_rects: &[Rect],
    ) -> Vec<Input> {
        let ctx = ui.ctx().clone();
        crate::text_layout::in_slides_language(&ctx, player.course(), || {
            self.show_slide(ui, player, media, covered_rects)
        })
    }

    #[allow(clippy::cognitive_complexity)]
    fn show_slide(
        &mut self,
        ui: &mut Ui,
        player: &Player<'_>,
        mut media: Option<(&mut MediaCache, &dyn MediaSource)>,
        covered_rects: &[Rect],
    ) -> Vec<Input> {
        // Entrances, exits and emphasis sample with the same preference as the rest of the view.
        player.set_reduced_motion(self.reduced_motion);
        self.last_resolved_cursor = None;
        let size = ui.available_size();
        if !size.x.is_finite() || !size.y.is_finite() || size.x <= 0.0 || size.y <= 0.0 {
            self.last_items.clear();
            self.current_slide_id = None;
            self.active_transition = None;
            self.last_bg = None;
            return Vec::new();
        }

        let (rect, _response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::ZERO, crate::design::PLAYER_GROUND);

        let current_slide = player.current_slide();
        let current_id = current_slide.map(|s| s.id.clone());
        let current_bg = current_slide.map(|s| player.course().slide_background(s).clone());

        let slide_size = match current_slide {
            Some(_) => player.course().slide_size,
            None => {
                self.last_items.clear();
                self.current_slide_id = None;
                self.active_transition = None;
                self.last_bg = None;
                self.pointer.double_click.reset();
                self.pointer.pressed_on_slide = false;
                return Vec::new();
            }
        };

        let now = ui.input(|i| i.time);
        if let Some((cache, _)) = media.as_mut() {
            let elapsed_ms = (now.max(0.0) * 1000.0).min(u64::MAX as f64) as u64;
            // Without a clock an animated picture shows its first frame.
            cache.set_animation_time((!self.reduced_motion).then_some(elapsed_ms));
        }

        // Opening the lightbox freezes the last painted base frame; closing
        // drops it. Replacing the box slide keeps the same base frame.
        let lightbox_open = player.lightbox_open();
        let lightbox_toggled = lightbox_open != self.lightbox_opened_at.is_some();
        if lightbox_toggled
            || (self.current_slide_id.is_some() && self.current_slide_id != current_id)
        {
            self.pointer.double_click.reset();
            self.pointer.pressed_on_slide = false;
        }
        if lightbox_open {
            if self.lightbox_opened_at.is_none() {
                self.lightbox_base_items = self.last_items.clone();
                self.lightbox_base_transform = self
                    .last_transform
                    .zip(self.phone.stage())
                    .map(|(transform, stage)| (transform, rect, stage.size()));
                self.lightbox_base_bg = self.last_bg.clone();
                self.lightbox_base_slide_id = self.current_slide_id.clone();
                self.lightbox_opened_at = Some(now);
            }
            if let Some((_, was, size)) = self.lightbox_base_transform
                && was != rect
                && let Some(fitted) = SlideTransform::fit(rect, size)
            {
                // The phone was turned: the column stays as it stood, all of it in view.
                self.lightbox_base_transform = Some((fitted, rect, size));
            }
        } else if self.lightbox_opened_at.take().is_some() {
            self.lightbox_base_items.clear();
            self.lightbox_base_transform = None;
            self.lightbox_base_bg = None;
            self.lightbox_box = None;
            self.lightbox_transform = None;
            // Closing the lightbox returns to the same base slide: no slide change.
            if let Some(base) = self.lightbox_base_slide_id.take() {
                self.current_slide_id = Some(base);
            }
        }

        if let Some(ref prev_id) = self.current_slide_id
            && Some(prev_id) != current_id.as_ref()
            && !lightbox_open
        {
            // A new slide shows its objects' looks at once, not blended from the last slide's.
            self.state_tweens.borrow_mut().clear();
            // A slide without a transition also ends one still running.
            self.active_transition = current_slide
                .and_then(|slide| slide.transition.as_ref())
                .map(|trans| ActiveTransition {
                    transition: if self.reduced_motion {
                        coursecraft_logic::animation::reduced_motion_transition(trans)
                    } else {
                        trans.clone()
                    },
                    start_time: now,
                    prev_items: self.last_items.clone(),
                    prev_bg: self.last_bg.clone(),
                });
        }
        self.current_slide_id = current_id;
        self.last_bg = current_bg;

        let mut events = ui.input(|i| i.events.clone());
        let ctx = ui.ctx().clone();
        let layer = ui.layer_id();
        let covered = |pos: Pos2| {
            covered_rects.iter().any(|rect| rect.contains(pos))
                || ctx.layer_id_at(pos) != Some(layer)
        };
        let was_column = self.phone.stage().is_some();
        let video_bar_rects: Vec<Rect> = self
            .last_video_bars
            .iter()
            .map(|bar| bar.layout.bar_rect)
            .collect();
        let modal = player.zoomed_object().is_some() || player.video_window_object().is_some();
        let scrolling = self.phone.read_input(
            ui,
            &events,
            self.last_transform.as_ref(),
            &self.last_items,
            &|pos| {
                modal
                    || self.pointer_blocked
                    || covered(pos)
                    || video_bar_rects.iter().any(|bar| bar.contains(pos))
            },
            &|id| {
                player
                    .current_slide()
                    .and_then(|slide| slide.object(id))
                    .is_some_and(|(object, _)| object.drag.is_some())
            },
        );
        let mut prune_inputs = Vec::new();
        if scrolling {
            // The finger scrolls: what it first touched is not pressed.
            self.pointer.end_gesture(&mut prune_inputs);
            self.pointer.pressed_on_slide = false;
            events.retain(|event| !is_press_event(event));
            self.pointer.touch_active = ui.input(|i| i.any_touches());
        }
        let column = self.phone.lay_out(ui.ctx(), player, rect);
        let stage = self.phone.stage().cloned();
        self.pointer.phone.clone_from(&stage);

        let Some(t) = column.or_else(|| SlideTransform::fit(rect, slide_size)) else {
            self.last_items.clear();
            self.last_video_bars.clear();
            self.last_overlay_occlusion.clear();
            return Vec::new();
        };
        if (was_column || stage.is_some()) && self.last_transform != Some(t) {
            // The slide before was drawn for another window or layout.
            self.active_transition = None;
            // What is being dragged was picked up in that layout.
            self.pointer.end_gesture(&mut prune_inputs);
        }
        self.last_transform = Some(t);
        // What the slide is laid out in: itself, or the window of a column.
        let stage_size = stage.as_ref().map_or(slide_size, |stage| stage.size());

        // A lightbox maps slide coordinates into the box instead of the whole
        // slide rect. The base underneath takes no hits.
        let box_transform = if lightbox_open {
            lightbox_box_rect(t.slide_rect(), slide_size)
                .and_then(|box_rect| SlideTransform::fit(box_rect, slide_size))
        } else {
            None
        };
        self.lightbox_box = box_transform.as_ref().map(SlideTransform::slide_rect);
        self.lightbox_transform = box_transform;
        let active_t = box_transform.unwrap_or(t);

        let pointer_ids = |view: &Self| -> (Option<String>, Option<String>) {
            let hovered = view
                .hovered_object()
                .or(view.keyboard_hover.as_deref())
                .map(str::to_owned);
            let pressed = match view.pointer.pressed.as_ref() {
                Some(Hit::Object(id)) => Some(id.clone()),
                _ => None,
            };
            (hovered, pressed)
        };
        let (initial_hovered, initial_pressed) = pointer_ids(self);
        // Objects with a state transition ease between looks on the wall clock, which keeps
        // running while the slide is paused. Reduced motion draws every state at once.
        let tweens = &self.state_tweens;
        let tween_motion = !self.reduced_motion;
        let now_ms = now * 1000.0;
        let compose_with_pointer = |hovered: Option<&str>, pressed: Option<&str>| {
            if tween_motion {
                compose_with_pointer_tween(player, hovered, pressed, TweenCtx { tweens, now_ms })
            } else {
                compose_with_pointer(player, hovered, pressed)
            }
        };
        let mut items =
            compose_with_pointer(initial_hovered.as_deref(), initial_pressed.as_deref());
        if self.reduced_motion {
            for item in &mut items {
                if let Visual::Marker { pulse, .. } = &mut item.visual {
                    *pulse = false;
                }
            }
        }
        settle_items(ui.ctx(), player, stage.as_deref(), &mut items);

        self.pointer
            .prune_uncomposed_with_inputs(&items, &mut prune_inputs);

        self.pointer.drop_targets = open_drop_targets(player);
        self.pointer.pointer_blocked = self.pointer_blocked;
        self.pointer.base_clicks_prevented = player.base_clicks_prevented();
        // Which objects are on the base layer, so the prevented flag blocks
        // hover only there and never on a visible layer's own objects.
        self.pointer.base_object_ids = Some(
            player
                .current_slide()
                .map(|slide| {
                    slide
                        .objects
                        .iter()
                        .map(|object| object.id.clone())
                        .collect()
                })
                .unwrap_or_default(),
        );
        self.pointer.draggable_specs = open_draggable_specs(player);
        self.pointer.slide_bounds = Some(window_rect(stage_size));
        self.pointer.markers_open = player.marker_open().is_some();
        self.pointer.keyboard_hover = self.keyboard_hover.clone();
        self.pointer.has_double_click_triggers = player.has_double_click_triggers();
        self.pointer.has_click_outside_triggers = player.has_click_outside_triggers();
        self.pointer.current_time_s = if now.is_finite() && now >= 0.0 {
            now
        } else {
            0.0
        };
        // An enlarged picture or video window is modal: the slide under it takes no pointer events.
        let zoom = player
            .zoomed_object()
            .map(str::to_owned)
            .zip(zoom_layout(player, t.slide_rect()));
        let video_window = player
            .video_window_object()
            .map(str::to_owned)
            .zip(video_window_layout(player, t.slide_rect()));

        let hover_pos = ui.input(|i| i.pointer.hover_pos());
        let bar_colors = crate::video_controls::VideoBarColors::from_player(player);
        let mut video_bars = Vec::new();
        if let Some((vid_id, layout)) = &video_window {
            if let Some(bar) = build_video_bar_view(
                player,
                vid_id,
                layout.video,
                t.scale(),
                bar_colors,
                hover_pos,
                &covered,
                None,
                self.external_hovered_video.as_deref(),
                self.focused_video_control.as_ref(),
                media.as_ref().map(|(_, s)| *s),
            ) {
                video_bars.push(bar);
            }
        } else if zoom.is_none() {
            for item in &items {
                if !item.is_state_extra
                    && let (
                        Hit::Object(id),
                        Visual::Video {
                            new_window: false,
                            controls,
                            ..
                        },
                    ) = (&item.hit, &item.visual)
                    && *controls != coursecraft_course::VideoControls::None
                    && !is_object_disabled_or_hidden(player, id)
                    && !blocked_by_modal_layer(player, id)
                    && !video_behind_dialog_scrim(&items, id)
                {
                    let video_rect = if let Some(geom) =
                        crate::compose::overlay_screen_geometry(&active_t, item)
                    {
                        let [x, y, w, h] = geom.screen_bounds();
                        Rect::from_min_size(Pos2::new(x, y), egui::vec2(w, h))
                    } else {
                        active_t.to_screen_rect(item.rect)
                    };
                    if let Some(bar) = build_video_bar_view(
                        player,
                        id,
                        video_rect,
                        active_t.scale(),
                        bar_colors,
                        hover_pos,
                        &covered,
                        Some((&active_t, &items)),
                        self.external_hovered_video.as_deref(),
                        self.focused_video_control.as_ref(),
                        media.as_ref().map(|(_, s)| *s),
                    ) {
                        video_bars.push(bar);
                    }
                }
            }
        }
        let bar_occluders: Vec<(Rect, Vec<Rect>)> = video_bars
            .iter()
            .map(|b| {
                let occ = if video_window.is_some() {
                    Vec::new()
                } else {
                    bar_occluder_rects(&active_t, &items, &b.object)
                };
                (b.layout.bar_rect, occ)
            })
            .collect();
        let covered_with_bars = |pos: Pos2| {
            covered(pos)
                || bar_occluders.iter().any(|(bar_rect, occ)| {
                    bar_rect.contains(pos) && !occ.iter().any(|r| r.contains(pos))
                })
        };
        let bar_inputs = handle_video_bar_pointer(
            &mut self.video_seek_drag,
            ui,
            player,
            &video_bars,
            &covered,
            if video_window.is_some() {
                None
            } else {
                Some((&active_t, &items))
            },
            media.as_ref().map(|(_, s)| *s),
        );
        self.last_video_bars = video_bars;

        let mut inputs = prune_inputs;
        if zoom.is_none() && video_window.is_none() {
            for event in &events {
                self.pointer.handle_player_event(
                    Some(player),
                    event,
                    &active_t,
                    &items,
                    &covered_with_bars,
                    &mut inputs,
                );
            }
        }
        if let Some(stage) = &stage {
            for input in &mut inputs {
                stage.to_slide(player, input);
            }
        }
        inputs.extend(bar_inputs);
        if let Some((_, layout)) = &zoom
            && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
            && ui.input(|i| i.pointer.primary_clicked())
            && rect.contains(pos)
            && !layout.picture.contains(pos)
            && !covered(pos)
        {
            inputs.push(Input::CloseZoom);
        }
        if let Some((_, layout)) = &video_window
            && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
            && ui.input(|i| i.pointer.primary_clicked())
            && rect.contains(pos)
            && !layout.video.contains(pos)
            && !covered(pos)
        {
            inputs.push(Input::CloseVideoWindow);
        }
        if self.pointer.value_drag.is_some() && !ui.input(|i| i.pointer.primary_down()) {
            self.pointer.value_drag = None;
        }
        let (next_hovered, next_pressed) = pointer_ids(self);
        if next_hovered != initial_hovered || next_pressed != initial_pressed {
            items = compose_with_pointer(next_hovered.as_deref(), next_pressed.as_deref());
            if self.reduced_motion {
                for item in &mut items {
                    if let Visual::Marker { pulse, .. } = &mut item.visual {
                        *pulse = false;
                    }
                }
            }
            settle_items(ui.ctx(), player, stage.as_deref(), &mut items);
        }
        if zoom.is_none() && video_window.is_none() {
            self.pointer
                .track_question_hover(&events, &active_t, &items, &covered_with_bars);
            let widget_focus = ui
                .memory(|m| m.has_focus(crate::focus::fill_in_id()))
                .then_some(crate::focus::FocusTarget::FillIn);
            crate::compose::QuestionInteraction {
                hovered: self.pointer.hovered_question.as_ref(),
                pressed: self.pointer.pressed_question.as_ref(),
                focused: widget_focus.as_ref().or(self.question_focus.as_ref()),
            }
            .apply(&mut items);
        }
        // Drop the blends of objects that were not composed this frame, and keep painting
        // while any blend is running: egui only repaints on input otherwise.
        {
            let mut blends = self.state_tweens.borrow_mut();
            blends.sweep();
            if blends.is_active(now_ms) {
                ui.ctx().request_repaint();
            }
        }
        for input in &inputs {
            if let Input::Click { object } = input {
                self.last_clicked_object = Some(object.clone());
            }
        }
        if let Some(pick) = self.pointer.word_bank_pick.or(self.keyboard_word_bank_pick) {
            for item in &mut items {
                if let Visual::WordBankWord {
                    bank,
                    picked,
                    state,
                    ..
                } = &mut item.visual
                    && *bank == pick
                    && !state.locked
                {
                    *picked = true;
                    state.selected = true;
                }
            }
        }
        let keyboard_drag = self.keyboard_drag.as_ref().and_then(|drag| {
            let item = items.iter().rev().find(|item| {
                !item.is_state_extra
                    && matches!(&item.hit, Hit::DragItem(id) | Hit::Object(id) if id == &drag.item)
            })?;
            let target = drag.target.as_ref().and_then(|target_id| {
                items.iter().rev().find(|item| {
                    !item.is_state_extra && matches!(&item.hit, Hit::Object(id) if id == target_id)
                })
            });
            let is_draggable_object = player
                .current_slide()
                .and_then(|s| s.object(&drag.item))
                .is_some_and(|(obj, _)| obj.drag.is_some());
            let lift = ItemDrag {
                item: drag.item.clone(),
                origin: item.rect,
                press: item.rect.center(),
                current: target.map_or(item.rect.center(), |target| target.rect.center()),
                is_draggable_object,
                targets: Vec::new(),
                bounds: self.pointer.slide_bounds,
                over_target: drag.target.clone(),
                scaled_pad: egui::Vec2::ZERO,
            };
            Some((lift, target.map(crate::compose::item_bounds)))
        });
        let lifted = if let Some(drag) = self.pointer.drag.as_ref() {
            Some(lifted_items(&items, drag))
        } else {
            keyboard_drag
                .as_ref()
                .map(|(lift, _)| lifted_items(&items, lift))
        };
        let display = lifted.as_deref().unwrap_or(&items);
        // A custom cursor picture to draw at the pointer once the slide is
        // painted (texture id, draw rect in screen points).
        let mut cursor_picture_draw: Option<(egui::TextureId, Rect)> = None;
        if self.pointer.drag.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if zoom.is_none()
            && video_window.is_none()
            && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
            && active_t.slide_rect().contains(pos)
            && !covered_with_bars(pos)
        {
            let slide_pos = active_t.to_slide_pos(pos);
            let hover_icon =
                hover_cursor_icon(player, display, &self.pointer.draggable_specs, slide_pos);
            let slide_cursor = player.current_slide().and_then(|s| s.cursor.as_ref());
            let resolved = crate::cursor::resolve_cursor(slide_cursor, hover_icon.is_some());
            self.last_resolved_cursor = Some(resolved.clone());
            match resolved {
                crate::cursor::ResolvedCursor::HoverDefault => {
                    if let Some(icon) = hover_icon {
                        ui.ctx().set_cursor_icon(icon);
                    }
                }
                crate::cursor::ResolvedCursor::Builtin(kind) => {
                    ui.ctx()
                        .set_cursor_icon(crate::cursor::builtin_cursor_icon(kind));
                }
                crate::cursor::ResolvedCursor::Picture {
                    src,
                    hotspot_x,
                    hotspot_y,
                } => {
                    if self.web_css_cursor {
                        // The published web player sets the CSS cursor
                        // (picture `url()` with a built-in fallback) after
                        // this frame; drawing it here too would double it.
                    } else {
                        // The rasterisation target follows the display DPI
                        // so an SVG stays sharp; the drawn size and hotspot
                        // come from the picture's natural size (1 px = 1 pt).
                        let ppp = ui.ctx().pixels_per_point();
                        let target = (
                            ((coursecraft_course::CURSOR_MAX_DRAW_PX as f32) * ppp)
                                .ceil()
                                .clamp(1.0, 4096.0) as u32,
                            ((coursecraft_course::CURSOR_MAX_DRAW_PX as f32) * ppp)
                                .ceil()
                                .clamp(1.0, 4096.0) as u32,
                        );
                        let texture = media.as_mut().and_then(|(cache, source)| {
                            match cache.texture_for(ui.ctx(), &src, *source, target) {
                                MediaView::Ready { texture, size } => Some((texture.id(), size)),
                                MediaView::Pending | MediaView::Failed(_) => None,
                            }
                        });
                        match texture.and_then(|(id, size)| {
                            let (nat_w, nat_h) =
                                media.as_ref().map_or((size[0], size[1]), |(cache, _)| {
                                    crate::cursor::cursor_natural_size(cache, &src, size)
                                });
                            crate::cursor::cursor_picture_layout(nat_w, nat_h, hotspot_x, hotspot_y)
                                .map(|layout| (id, layout))
                        }) {
                            Some((id, layout)) => {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::None);
                                cursor_picture_draw = Some((
                                    id,
                                    Rect::from_min_size(pos - layout.hotspot_offset, layout.size),
                                ));
                            }
                            None => {
                                // No picture (yet): keep a visible pointer.
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
                            }
                        }
                    }
                }
            }
        }
        let drop_outline = if let Some(drag) = self.pointer.drag.as_ref() {
            let delta = drag.current - drag.press;
            if !delta.x.is_finite() || !delta.y.is_finite() {
                None
            } else {
                let centre = drag.origin.translate(delta).center();
                if parse_word_bank_drag(&drag.item).is_some()
                    || parse_word_bank_blank_drag(&drag.item).is_some()
                {
                    items
                        .iter()
                        .rev()
                        .find(|item| {
                            matches!(&item.hit, Hit::WordBankBlank(_))
                                && crate::compose::item_hit_test(item, centre)
                        })
                        .map(crate::compose::item_bounds)
                } else {
                    let targets = if drag.is_draggable_object {
                        &drag.targets
                    } else {
                        &self.pointer.drop_targets
                    };
                    top_drop_target(&items, targets, centre).map(crate::compose::item_bounds)
                }
            }
        } else {
            keyboard_drag.as_ref().and_then(|(_, target)| *target)
        };

        let theme = Some(&player.course().theme);
        if zoom.is_some() || video_window.is_some() {
            self.last_overlay_occlusion.clear();
        } else {
            self.last_overlay_occlusion =
                compute_slide_overlay_occlusions(&active_t, display, drop_outline);
        }
        let slide_bg = player
            .current_slide()
            .map(|s| player.course().slide_background(s));

        let mut transition_info = None;
        if !lightbox_open && let Some(ref trans) = self.active_transition {
            let dur_sec = trans.transition.duration_ms as f64 / 1000.0;
            let elapsed = now - trans.start_time;
            if dur_sec <= 0.0 || elapsed >= dur_sec {
                self.active_transition = None;
            } else {
                let p = (elapsed / dur_sec).clamp(0.0, 1.0) as f32;
                let sample = coursecraft_logic::animation::sample_transition(
                    &trans.transition,
                    p,
                    stage_size,
                );
                transition_info = Some((
                    trans.transition.effect.clone(),
                    sample,
                    trans.prev_items.clone(),
                    trans.prev_bg.clone(),
                ));
                ui.ctx().request_repaint();
            }
        }

        if let Some((_effect, sample, prev_items, prev_bg)) = transition_info {
            paint_transition_sample(
                &painter,
                &t,
                &sample,
                theme,
                prev_bg.as_ref(),
                &prev_items,
                slide_bg,
                display,
                self.pointer.highlight(),
                media.as_mut().map(|(c, s)| (&mut **c, *s)),
            );
        } else if let Some(box_rect) = box_transform.as_ref().map(SlideTransform::slide_rect) {
            // Base slide, frozen, then the dim backdrop and the boxed slide. A column under
            // the box keeps the window it was laid out in.
            let (base_t, base_painter) = match self.lightbox_base_transform {
                Some((base, ..)) => {
                    let clip = base.slide_rect().union(painter.clip_rect());
                    (base, painter.with_clip_rect(clip))
                }
                None => (t, painter.clone()),
            };
            paint::paint_background(
                &base_painter,
                &base_t,
                theme,
                self.lightbox_base_bg.as_ref(),
                (0.0, 0.0),
            );
            let mut base_items = self.lightbox_base_items.clone();
            for item in &mut base_items {
                item.hit = Hit::None;
            }
            paint::paint_items(
                &base_painter,
                &base_t,
                &base_items,
                Highlight::default(),
                media.as_mut().map(|(c, s)| (&mut **c, *s)),
                theme,
                self.lightbox_base_bg.as_ref(),
                (0.0, 0.0),
            );

            let progress = if self.reduced_motion {
                1.0
            } else {
                self.lightbox_opened_at.map_or(1.0, |start| {
                    ((now - start) / LIGHTBOX_FADE_SECONDS).clamp(0.0, 1.0) as f32
                })
            };
            if progress < 1.0 {
                ui.ctx().request_repaint();
            }
            let alpha = (LIGHTBOX_BACKDROP * 255.0 * progress)
                .round()
                .clamp(0.0, 255.0) as u8;
            base_painter.rect_filled(
                base_t.slide_rect(),
                CornerRadius::ZERO,
                Color32::from_black_alpha(alpha),
            );
            let border = crate::design::palette(ui.ctx()).border;
            painter.rect_stroke(
                box_rect,
                CornerRadius::same(8),
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            );

            let painted =
                blank_live_widget_text(display, &mut |i| widget_inert(player, display, i));
            let box_painter = painter.with_clip_rect(box_rect);
            paint::paint_background(&box_painter, &active_t, theme, slide_bg, (0.0, 0.0));
            paint_items_with_inline_bars(
                &box_painter,
                &active_t,
                &painted,
                self.pointer.highlight(),
                media.as_mut().map(|(c, s)| (&mut **c, *s)),
                theme,
                slide_bg,
                self.web_dom_overlays,
                if zoom.is_none() && video_window.is_none() {
                    &self.last_video_bars
                } else {
                    &[]
                },
            );
        } else {
            let painted =
                blank_live_widget_text(display, &mut |i| widget_inert(player, display, i));
            paint::paint_background(&painter, &t, theme, slide_bg, (0.0, 0.0));
            paint_items_with_inline_bars(
                &painter,
                &t,
                &painted,
                self.pointer.highlight(),
                media.as_mut().map(|(c, s)| (&mut **c, *s)),
                theme,
                slide_bg,
                self.web_dom_overlays,
                if zoom.is_none() && video_window.is_none() {
                    &self.last_video_bars
                } else {
                    &[]
                },
            );
        }

        // An enlarged picture: a dim backdrop over the slide, then the picture's own
        // composed item fitted to the stage. It reuses the picture's painter, so every
        // style (adjustments, shape, border) shows exactly as on the slide.
        if let Some((zoom_id, layout)) = &zoom {
            painter.rect_filled(
                t.slide_rect(),
                CornerRadius::ZERO,
                Color32::from_black_alpha((ZOOM_BACKDROP * 255.0).round().clamp(0.0, 255.0) as u8),
            );
            if let Some(source) = items.iter().find(|item| {
                !item.is_state_extra && matches!(&item.hit, Hit::Object(id) if id == zoom_id)
            }) {
                let mut big = source.clone();
                big.rect = Rect::from_min_max(
                    active_t.to_slide_pos(layout.picture.min),
                    active_t.to_slide_pos(layout.picture.max),
                );
                big.hit = Hit::None;
                big.rotation = 0.0;
                big.opacity = 1.0;
                big.dimmed = false;
                big.clip = None;
                big.clip_rect = None;
                big.shadow = None;
                big.glow = None;
                big.backdrop = None;
                big.group_anim = None;
                big.anim = crate::compose::AnimLook {
                    scale: (1.0, 1.0),
                    tint: None,
                    mask: None,
                    state_scale: 1.0,
                };
                paint::paint_items(
                    &painter,
                    &active_t,
                    &[big],
                    Highlight::default(),
                    media.as_mut().map(|(c, s)| (&mut **c, *s)),
                    theme,
                    slide_bg,
                    (0.0, 0.0),
                );
            }
        }

        // Video opened in a new window: dim backdrop over the slide, then a dark
        // rounded window frame with the decoded frame (on desktop/preview), poster,
        // or a subtle play/loading fallback. On web, `MediaDriver` positions the real
        // HTML `<video>` over `layout.video`.
        if let Some((vid_id, layout)) = &video_window {
            painter.rect_filled(
                t.slide_rect(),
                CornerRadius::ZERO,
                Color32::from_black_alpha((ZOOM_BACKDROP * 255.0).round().clamp(0.0, 255.0) as u8),
            );
            let rounding = CornerRadius::same(8);
            painter.rect_filled(layout.video, rounding, Color32::from_rgb(0x14, 0x14, 0x18));
            let mut drawn = false;
            let poster = player
                .current_slide()
                .and_then(|slide| slide.object(vid_id))
                .and_then(|(obj, _)| match &obj.kind {
                    coursecraft_course::ObjectKind::Video { poster, .. } => poster.as_deref(),
                    _ => None,
                });
            if let Some((cache, source)) = media.as_mut() {
                if let Some(frame) = source.video_frame(vid_id)
                    && let Some(MediaView::Ready { texture, size }) =
                        cache.video_texture(ui.ctx(), vid_id, &frame)
                {
                    let tex_size = (size[0] as f32, size[1] as f32);
                    if let Some(dest_rect) = paint::image_dest_rect(layout.video, tex_size, None) {
                        painter.image(texture.id(), dest_rect, paint::FULL_UV, Color32::WHITE);
                        drawn = true;
                    }
                }
                if !drawn && let Some(poster_src) = poster {
                    let target_px =
                        paint::image_target_px(layout.video, ui.ctx().pixels_per_point());
                    if let MediaView::Ready { texture, size } =
                        cache.texture_for(ui.ctx(), poster_src, *source, target_px)
                    {
                        let tex_size = (size[0] as f32, size[1] as f32);
                        if let Some(dest_rect) =
                            paint::image_dest_rect(layout.video, tex_size, None)
                        {
                            painter.image(texture.id(), dest_rect, paint::FULL_UV, Color32::WHITE);
                            drawn = true;
                        }
                    }
                }
            }
            if !drawn {
                let center = layout.video.center();
                let r = (layout.video.height() * 0.08).clamp(16.0, 32.0);
                painter.circle_filled(center, r, Color32::from_white_alpha(0x18));
                painter.circle_stroke(center, r, Stroke::new(1.5, Color32::from_white_alpha(0x55)));
                let tri = r * 0.45;
                let pts = vec![
                    egui::pos2(center.x - tri * 0.45, center.y - tri * 0.7),
                    egui::pos2(center.x + tri * 0.85, center.y),
                    egui::pos2(center.x - tri * 0.45, center.y + tri * 0.7),
                ];
                painter.add(egui::epaint::PathShape::convex_polygon(
                    pts,
                    Color32::from_white_alpha(0xCC),
                    Stroke::NONE,
                ));
            }
            let border = crate::design::palette(ui.ctx()).border;
            painter.rect_stroke(
                layout.video,
                rounding,
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            );
        }

        if zoom.is_none() && video_window.is_some() {
            for bar in &self.last_video_bars {
                crate::video_controls::paint_video_bar(&painter, bar);
            }
        }

        if let Some(rect) = drop_outline {
            let accent = theme
                .and_then(|th| crate::color::parse_color(&th.accent))
                .unwrap_or(Color32::from_rgb(0x2F, 0x6F, 0xEB));
            let width = (2.0 * active_t.scale()).max(1.0);
            painter.with_clip_rect(active_t.slide_rect()).rect_stroke(
                active_t.to_screen_rect(rect),
                CornerRadius::ZERO,
                Stroke::new(width, accent),
                StrokeKind::Outside,
            );
        }

        if (self.active_transition.is_none() || lightbox_open)
            && zoom.is_none()
            && video_window.is_none()
        {
            inputs.extend(show_question_widgets(ui, player, &active_t, &items, theme));
            inputs.extend(self.show_text_entry_widgets(ui, player, &active_t, &items, theme));
        }

        // Text fields set their own I-beam cursor on hover, over the hidden
        // slide cursor (and over a drawn cursor picture, whose OS cursor is
        // hidden too): put the hiding back last so it wins the frame.
        if matches!(
            self.last_resolved_cursor,
            Some(crate::cursor::ResolvedCursor::Builtin(
                coursecraft_course::BuiltinCursor::None
            ))
        ) || cursor_picture_draw.is_some()
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
        }

        // A custom cursor picture rides at the pointer, over the slide
        // (the OS cursor is hidden for this frame; see the cursor block).
        if let Some((texture_id, dest)) = cursor_picture_draw {
            painter.with_clip_rect(active_t.slide_rect()).image(
                texture_id,
                dest,
                paint::FULL_UV,
                Color32::WHITE,
            );
        }

        self.last_items = items;

        inputs
    }
}

/// Bring composed items to where they are drawn: their places on the slide with the prompt's
/// text making room, or their places in the column of a phone.
fn settle_items(
    ctx: &egui::Context,
    player: &Player<'_>,
    stage: Option<&PhoneStage>,
    items: &mut Vec<DrawItem>,
) {
    crate::text_layout::fill_item_links(ctx, items);
    if let Some(stage) = stage {
        stage.reflow(ctx, items);
        crate::fill_marker_card_rects(ctx, items, stage.size());
        return;
    }
    let slide_size = player.course().slide_size;
    crate::fill_marker_card_rects(ctx, items, slide_size);
    if let Some(slide) = player.current_slide() {
        crate::adjust_question_prompt_layout(
            ctx,
            items,
            slide,
            Some(&player.course().theme),
            slide_size,
        );
    }
}

/// The items of the slide composed again outside a frame, as the view draws them.
#[must_use]
pub fn compose_as_drawn(
    ctx: &egui::Context,
    player: &Player<'_>,
    stage: Option<&PhoneStage>,
) -> Vec<DrawItem> {
    crate::text_layout::in_slides_language(ctx, player.course(), || {
        let stage = stage.and_then(|stage| stage.again(ctx, player));
        let mut items = crate::compose::compose(player);
        settle_items(ctx, player, stage.as_ref(), &mut items);
        items
    })
}

fn is_object_disabled_or_hidden(player: &Player<'_>, id: &str) -> bool {
    matches!(player.object_state(id), Some("disabled") | Some("hidden"))
}

fn has_click_trigger(triggers: &[coursecraft_course::Trigger], id: &str) -> bool {
    triggers.iter().any(|t| {
        !t.disabled
            && matches!(
                &t.when,
                coursecraft_course::Event::Click { object }
                    | coursecraft_course::Event::DoubleClick { object }
                    if object == id
            )
    })
}

/// Whether an open dialog layer or a visible `prevent_base_clicks` layer blocks
/// input on the owning layer of `id`.
pub(crate) fn blocked_by_modal_layer(player: &Player<'_>, id: &str) -> bool {
    let Some(slide) = player.current_slide() else {
        return false;
    };
    let layer_id = if let Some((_, layer_id)) = slide.object(id) {
        layer_id
    } else if let Some((_, layer_id)) = slide.interactive_group(id) {
        layer_id
    } else {
        None
    };
    player.layer_input_blocked(layer_id)
}

fn is_zoomable_picture(obj: &coursecraft_course::Object) -> bool {
    !obj.decorative
        && matches!(
            obj.kind,
            coursecraft_course::ObjectKind::Image { zoomable: true, .. }
        )
}

pub(crate) fn is_object_clickable(player: &Player<'_>, id: &str) -> bool {
    let Some(slide) = player.current_slide() else {
        return false;
    };
    if let Some((_group, owner)) = slide.interactive_group(id) {
        if is_object_disabled_or_hidden(player, id) {
            return false;
        }
        if let Some(layer_id) = owner
            && !player
                .state()
                .visible_layers
                .iter()
                .any(|lid| lid == layer_id)
        {
            return false;
        }
        if player.layer_input_blocked(owner) {
            return false;
        }
        return true;
    }
    let masters = player.course().slide_masters(slide);
    let (obj, owner) = if let Some((obj, layer_id)) = slide.object(id) {
        (obj, layer_id)
    } else if let Some(obj) = masters
        .iter()
        .rev()
        .find_map(|m| m.objects.iter().find(|o| o.id == id))
    {
        (obj, None)
    } else {
        return false;
    };

    if player.layer_input_blocked(owner) {
        return false;
    }

    if matches!(
        obj.kind,
        coursecraft_course::ObjectKind::Button { .. }
            | coursecraft_course::ObjectKind::Hotspot { .. }
            | coursecraft_course::ObjectKind::Marker { .. }
            | coursecraft_course::ObjectKind::Video { .. }
    ) || obj.kind.input_kind().is_some()
        || is_zoomable_picture(obj)
        || player.click_changes_state(obj)
    {
        return true;
    }

    has_click_trigger(&slide.triggers, id)
        || player.state().visible_layers.iter().any(|lid| {
            slide
                .layer(lid)
                .is_some_and(|l| has_click_trigger(&l.triggers, id))
        })
        || masters.iter().any(|m| has_click_trigger(&m.triggers, id))
}

fn hover_cursor_icon(
    player: &Player<'_>,
    items: &[DrawItem],
    draggable_specs: &[(String, Vec<String>)],
    slide_pos: Pos2,
) -> Option<egui::CursorIcon> {
    match hit_test(items, slide_pos)? {
        Hit::None | Hit::QuestionChrome(_) => None,
        Hit::Choice(_)
        | Hit::SequenceMove { .. }
        | Hit::HotspotImage
        | Hit::DragItem(_)
        | Hit::WordBankBlank(_)
        | Hit::WordBankWord(_)
            if player.base_clicks_prevented() =>
        {
            None
        }
        Hit::Choice(_) | Hit::SequenceMove { .. } | Hit::HotspotImage | Hit::WordBankBlank(_) => {
            Some(egui::CursorIcon::PointingHand)
        }
        Hit::DragItem(_) | Hit::WordBankWord(_) => Some(egui::CursorIcon::Grab),
        Hit::TextLink { object, .. } => {
            if is_object_disabled_or_hidden(player, &object)
                || blocked_by_modal_layer(player, &object)
            {
                None
            } else {
                Some(egui::CursorIcon::PointingHand)
            }
        }
        Hit::Object(id) => {
            if is_object_disabled_or_hidden(player, &id) {
                return None;
            }
            if draggable_specs.iter().any(|(obj_id, _)| obj_id == &id) {
                return Some(egui::CursorIcon::Grab);
            }
            if player
                .current_slide()
                .and_then(|slide| slide.object(&id))
                .is_some_and(|(obj, _)| is_zoomable_picture(obj))
                && player.zoom_target_ok(&id)
            {
                Some(egui::CursorIcon::ZoomIn)
            } else if player.video_window_target_ok(&id) || is_object_clickable(player, &id) {
                Some(egui::CursorIcon::PointingHand)
            } else {
                None
            }
        }
    }
}

impl SlideView {
    /// What was typed before the question about a restart waits behind it and is committed
    /// when the learner goes on. When the course did start again it is thrown away.
    fn keep_text_over_restart_question(&mut self, player: &Player<'_>) {
        let entry = player.slide_entry_seq();
        if player.restart_asked() {
            self.restart_asked_on.get_or_insert(entry);
        } else if self.restart_asked_on.take().is_some_and(|on| on != entry) {
            self.text_buffers.clear();
        }
    }

    /// Draw a real text field over every enabled text-entry object. Text is
    /// committed to the runtime on Enter (single-line) or when focus leaves.
    fn show_text_entry_widgets(
        &mut self,
        ui: &mut Ui,
        player: &Player<'_>,
        t: &SlideTransform,
        items: &[DrawItem],
        theme: Option<&coursecraft_course::Theme>,
    ) -> Vec<Input> {
        let mut inputs = Vec::new();
        let Some(slide_id) = player.current_slide().map(|s| s.id.clone()) else {
            self.text_buffers.clear();
            return inputs;
        };
        self.text_buffers.retain(|(sid, _), _| sid == &slide_id);
        self.keep_text_over_restart_question(player);
        let text = theme
            .and_then(|th| crate::color::parse_color(&th.text))
            .map_or(Color32::from_rgb(0x1F, 0x1F, 0x1F), crate::paint::box_ink);
        let accent = theme
            .and_then(|th| crate::color::parse_color(&th.accent))
            .unwrap_or_else(|| Color32::from_rgb(0x2F, 0x6F, 0xEB));
        let mut host = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(t.slide_rect())
                .id_salt("input-text-widgets"),
        );
        host.set_clip_rect(t.slide_rect());
        let scale = t.scale();
        let font = crate::font::question_body_font(ui.ctx(), theme, (22.0 * scale).max(1.0));
        for item in items {
            let Visual::TextEntry {
                text: current,
                placeholder,
                multiline,
            } = &item.visual
            else {
                continue;
            };
            if item.dimmed || widget_inert(player, items, item) {
                continue;
            }
            let Hit::Object(object) = &item.hit else {
                continue;
            };
            let screen = t.to_screen_rect(item.rect);
            if !screen.is_positive() {
                continue;
            }
            // A field inside a scrolling panel is clipped to the panel's viewport.
            let clip = item.clip_rect.map_or(t.slide_rect(), |c| {
                t.to_screen_rect(c).intersect(t.slide_rect())
            });
            if !clip.intersects(screen) {
                continue;
            }
            host.set_clip_rect(clip);
            let id = crate::focus::input_text_id(object);
            let key = (slide_id.clone(), object.clone());
            let has_focus = host.memory(|m| m.has_focus(id));
            let mut buffer = if has_focus {
                self.text_buffers
                    .get(&key)
                    .cloned()
                    .unwrap_or_else(|| current.clone())
            } else {
                current.clone()
            };
            // Focus left this field since the last frame (Tab, or a click elsewhere):
            // commit the text it held instead of resetting it to the old value.
            let mut committed = false;
            if !has_focus
                && let Some(pending) = self.text_buffers.remove(&key)
                && pending != *current
            {
                inputs.push(Input::SetInputValue {
                    object: object.clone(),
                    value: Value::Text(pending.clone()),
                });
                buffer = pending;
                committed = true;
            }
            apply_slide_widget_style(
                host.style_mut(),
                &font,
                scale,
                text,
                accent,
                screen.height(),
            );
            let pad_x = (8.0 * scale).clamp(0.0, 127.0).round() as i8;
            let pad_y = if *multiline {
                (4.0 * scale).clamp(0.0, 127.0) as i8
            } else {
                ((screen.height() - font.size * 1.3) * 0.5).clamp(0.0, 127.0) as i8
            };
            let hint = egui::RichText::new(placeholder.clone())
                .font(font.clone())
                .color(Color32::from_rgb(0x8A, 0x8A, 0x8A));
            let edit = if *multiline {
                egui::TextEdit::multiline(&mut buffer)
            } else {
                egui::TextEdit::singleline(&mut buffer)
            };
            let response = host.put(
                screen,
                edit.id(id)
                    .interactive(!player.input_locked(object))
                    .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(pad_x, pad_y)))
                    .hint_text(hint)
                    .text_color(text)
                    .desired_width(screen.width().max(0.0))
                    .font(font.clone()),
            );
            if has_focus || response.has_focus() {
                self.text_buffers.insert(key.clone(), buffer.clone());
            }
            let enter = !*multiline
                && response.has_focus()
                && host.input(|i| i.key_pressed(egui::Key::Enter));
            if !committed && (enter || response.lost_focus()) && buffer != *current {
                inputs.push(Input::SetInputValue {
                    object: object.clone(),
                    value: Value::Text(buffer),
                });
                self.text_buffers.remove(&key);
            }
        }
        inputs
    }
}

/// Whether `input` is an act of the learner that may run triggers or leave the slide, so what
/// is typed in a field is saved before it.
fn is_act(input: &Input) -> bool {
    matches!(
        input,
        Input::Click { .. }
            | Input::DoubleClick { .. }
            | Input::RightClick { .. }
            | Input::SlideBackgroundClick
            | Input::LinkClicked { .. }
            | Input::CustomButton { .. }
            | Input::Menu
            | Input::OpenResource { .. }
            | Input::OpenMenuLink { .. }
            | Input::SelectChoice { .. }
            | Input::HotspotClicked { .. }
            | Input::MarkerToggled { .. }
            | Input::VideoPlayPause { .. }
            | Input::ObjectDropped { .. }
            | Input::DragDropped { .. }
            | Input::Submit
            | Input::Next
            | Input::Previous
            | Input::SwipeNext
            | Input::SwipePrevious
            | Input::GoTo { .. }
            | Input::CloseLightbox
            | Input::ExitReview
    )
}

/// The object an act was on, when it was on one.
fn acted_on(input: &Input) -> Option<&str> {
    match input {
        Input::Click { object } | Input::DoubleClick { object } | Input::RightClick { object } => {
            Some(object)
        }
        _ => None,
    }
}

impl SlideView {
    /// Put the text the learner typed before the acts among `inputs`, so that their triggers
    /// read it and it is not lost when they leave the slide. The host does not wait for the
    /// field to lose the focus: a long press may leave it there.
    pub(crate) fn save_text_first(
        &mut self,
        player: &Player<'_>,
        focus: &mut crate::focus::FocusManager,
        inputs: &mut Vec<Input>,
    ) {
        if !inputs.iter().any(is_act) {
            return;
        }
        let Some(slide) = player.current_slide() else {
            return;
        };
        let is_entry = |object: &str| {
            slide.object(object).is_some_and(|(obj, _)| {
                matches!(obj.kind, coursecraft_course::ObjectKind::TextEntry { .. })
            })
        };
        let (mut first, rest): (Vec<_>, Vec<_>) =
            std::mem::take(inputs)
                .into_iter()
                .partition(|input| match input {
                    Input::TextEntered { .. } => true,
                    Input::SetInputValue { object, .. } => is_entry(object),
                    _ => false,
                });
        // A click in the field itself does not leave it.
        let keeps = |object: &str| {
            rest.iter()
                .filter(|input| is_act(input))
                .all(|input| acted_on(input) == Some(object))
        };
        first.extend(focus.take_pending_text(keeps));
        self.text_buffers.retain(|(on, object), text| {
            if on != &slide.id || keeps(object) {
                return true;
            }
            let shown = self.last_items.iter().find_map(|item| match &item.visual {
                Visual::TextEntry { text, .. } if item.hit == Hit::Object(object.clone()) => {
                    Some(text)
                }
                _ => None,
            });
            if shown.is_some_and(|shown| shown != text) {
                first.push(Input::SetInputValue {
                    object: object.clone(),
                    value: Value::Text(text.clone()),
                });
            }
            false
        });
        first.extend(rest);
        *inputs = first;
    }
}

fn video_behind_dialog_scrim(items: &[DrawItem], object_id: &str) -> bool {
    let Some(idx) = items.iter().position(|item| {
        !item.is_state_extra && matches!(&item.hit, Hit::Object(id) if id == object_id)
    }) else {
        return false;
    };
    items[idx + 1..]
        .iter()
        .any(|above| above.opacity > 0.0 && matches!(above.visual, Visual::DialogScrim { .. }))
}

fn bar_occluder_rects(t: &SlideTransform, items: &[DrawItem], object_id: &str) -> Vec<Rect> {
    let Some(idx) = items.iter().position(|item| {
        !item.is_state_extra && matches!(&item.hit, Hit::Object(id) if id == object_id)
    }) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut scratch = Vec::new();
    for above in &items[idx + 1..] {
        if !above.opacity.is_finite()
            || above.opacity <= 0.0
            || above
                .group_anim
                .as_ref()
                .is_some_and(|ga| !ga.sample.opacity.is_finite() || ga.sample.opacity <= 0.0)
        {
            continue;
        }
        if matches!(above.visual, Visual::DialogScrim { .. }) {
            out.push(t.slide_rect());
            return out;
        }
        scratch.clear();
        crate::paint::item_drawn_screen_rects(t, above, &mut scratch);
        out.extend(scratch.iter().copied());
    }
    out
}

fn bar_occluded_by_slide(
    t: &SlideTransform,
    items: &[DrawItem],
    object_id: &str,
    pos: Pos2,
) -> bool {
    let Some(idx) = items.iter().position(|item| {
        !item.is_state_extra && matches!(&item.hit, Hit::Object(id) if id == object_id)
    }) else {
        return false;
    };
    let mut scratch = Vec::new();
    for above in &items[idx + 1..] {
        if !above.opacity.is_finite()
            || above.opacity <= 0.0
            || above
                .group_anim
                .as_ref()
                .is_some_and(|ga| !ga.sample.opacity.is_finite() || ga.sample.opacity <= 0.0)
        {
            continue;
        }
        if matches!(above.visual, Visual::DialogScrim { .. }) {
            return true;
        }
        scratch.clear();
        crate::paint::item_drawn_screen_rects(t, above, &mut scratch);
        if scratch.iter().any(|r| r.contains(pos)) {
            return true;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn paint_items_with_inline_bars(
    painter: &egui::Painter,
    t: &SlideTransform,
    items: &[DrawItem],
    highlight: paint::Highlight,
    mut media: Option<(&mut MediaCache, &dyn MediaSource)>,
    theme: Option<&coursecraft_course::Theme>,
    slide_bg: Option<&Color>,
    web_dom_overlays: bool,
    bars: &[crate::video_controls::VideoBarView],
) {
    if bars.is_empty() {
        paint::paint_items_with_clip_opts(
            painter,
            t,
            items,
            highlight,
            media,
            theme,
            slide_bg,
            (0.0, 0.0),
            paint::PaintClip::Slide,
            web_dom_overlays,
        );
        return;
    }
    let mut start = 0usize;
    let mut i = 0usize;
    while i < items.len() {
        let group_end = if let Some(ga) = items[i].group_anim.as_ref() {
            let mut end = i + 1;
            while end < items.len()
                && items[end]
                    .group_anim
                    .as_ref()
                    .is_some_and(|other| other.id == ga.id)
            {
                end += 1;
            }
            end
        } else {
            i + 1
        };
        let matching_bars: Vec<&crate::video_controls::VideoBarView> = (i..group_end)
            .filter_map(|idx| {
                let item = &items[idx];
                if !item.is_state_extra
                    && let (
                        Hit::Object(id),
                        Visual::Video {
                            new_window: false, ..
                        },
                    ) = (&item.hit, &item.visual)
                {
                    bars.iter().find(|b| b.object == *id)
                } else {
                    None
                }
            })
            .collect();
        if !matching_bars.is_empty() {
            paint::paint_items_from(
                painter,
                t,
                &items[..group_end],
                start,
                highlight.clone(),
                media.as_mut().map(|(c, s)| (&mut **c, *s)),
                theme,
                slide_bg,
                (0.0, 0.0),
                paint::PaintClip::Slide,
                web_dom_overlays,
            );
            for bar in matching_bars {
                crate::video_controls::paint_video_bar(painter, bar);
            }
            start = group_end;
        }
        i = group_end;
    }
    if start < items.len() {
        paint::paint_items_from(
            painter,
            t,
            items,
            start,
            highlight,
            media,
            theme,
            slide_bg,
            (0.0, 0.0),
            paint::PaintClip::Slide,
            web_dom_overlays,
        );
    }
}

fn handle_video_bar_pointer(
    video_seek_drag: &mut Option<String>,
    ui: &egui::Ui,
    _player: &Player<'_>,
    video_bars: &[crate::video_controls::VideoBarView],
    covered: &dyn Fn(Pos2) -> bool,
    slide_ctx: Option<(&SlideTransform, &[DrawItem])>,
    source: Option<&dyn MediaSource>,
) -> Vec<Input> {
    let (clicked, pressed, down, interact_pos, latest_pos) = ui.input(|i| {
        (
            i.pointer.primary_clicked(),
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.interact_pos(),
            i.pointer.latest_pos(),
        )
    });
    let bar_visible_at = |bar: &crate::video_controls::VideoBarView, pos: Pos2| {
        bar.layout.bar_rect.contains(pos)
            && slide_ctx.is_none_or(|(t, items)| !bar_occluded_by_slide(t, items, &bar.object, pos))
    };
    let mut inputs = Vec::new();
    if pressed
        && let Some(pos) = interact_pos.or(latest_pos)
        && !covered(pos)
        && let Some(bar) = video_bars.iter().rev().find(|b| bar_visible_at(b, pos))
        && bar.duration_ms.is_some()
        && bar.layout.seek_rect.is_some_and(|r| r.contains(pos))
    {
        *video_seek_drag = Some(bar.object.clone());
    }

    if let Some(drag_obj) = video_seek_drag.clone()
        && let Some(pos) = latest_pos.or(interact_pos)
        && let Some(bar) = video_bars.iter().rev().find(|b| b.object == drag_obj)
        && let Some(seek_rect) = bar.layout.seek_rect
        && bar.duration_ms.is_some()
    {
        let ms = crate::video_controls::seek_file_ms_from_pos_rtl(
            pos,
            seek_rect,
            &bar.clip_map,
            bar.layout.rtl,
        );
        let file_dur = source.and_then(|s| s.media_duration_ms(&bar.object));
        inputs.push(Input::VideoSeek {
            object: bar.object.clone(),
            ms,
            duration_ms: file_dur,
        });
    } else if clicked
        && let Some(pos) = interact_pos.or(latest_pos)
        && !covered(pos)
        && let Some(bar) = video_bars.iter().rev().find(|b| bar_visible_at(b, pos))
    {
        if bar.layout.play_rect.contains(pos) {
            inputs.push(Input::VideoPlayPause {
                object: bar.object.clone(),
            });
        } else if bar.layout.mute_rect.is_some_and(|r| r.contains(pos)) {
            inputs.push(Input::VideoToggleMute {
                object: bar.object.clone(),
            });
        } else if let Some(seek_rect) = bar.layout.seek_rect
            && seek_rect.contains(pos)
            && bar.duration_ms.is_some()
        {
            let ms = crate::video_controls::seek_file_ms_from_pos_rtl(
                pos,
                seek_rect,
                &bar.clip_map,
                bar.layout.rtl,
            );
            let file_dur = source.and_then(|s| s.media_duration_ms(&bar.object));
            inputs.push(Input::VideoSeek {
                object: bar.object.clone(),
                ms,
                duration_ms: file_dur,
            });
        }
    }

    if !down {
        *video_seek_drag = None;
    }
    inputs
}

#[allow(clippy::too_many_arguments)]
fn build_video_bar_view(
    player: &Player<'_>,
    object_id: &str,
    video_rect: Rect,
    scale: f32,
    colors: crate::video_controls::VideoBarColors,
    hover_pos: Option<Pos2>,
    covered: &dyn Fn(Pos2) -> bool,
    slide_ctx: Option<(&SlideTransform, &[DrawItem])>,
    external_hovered: Option<&str>,
    focused_control: Option<&(String, crate::video_controls::VideoControlKind)>,
    source: Option<&dyn MediaSource>,
) -> Option<crate::video_controls::VideoBarView> {
    let slide = player.current_slide()?;
    let (obj, _) = slide.object(object_id)?;
    let controls = match &obj.kind {
        coursecraft_course::ObjectKind::Video { controls, .. } => *controls,
        _ => return None,
    };
    let playing = player.is_media_playing(object_id);
    let hovered = hover_pos.is_some_and(|p| {
        video_rect.contains(p)
            && !covered(p)
            && slide_ctx.is_none_or(|(t, items)| !bar_occluded_by_slide(t, items, object_id, p))
    }) || external_hovered == Some(object_id);
    let focused = focused_control
        .filter(|(obj_id, _)| obj_id == object_id)
        .map(|(_, kind)| *kind);
    if !crate::video_controls::video_bar_visible(controls, playing, hovered, focused.is_some()) {
        return None;
    }
    let layout = crate::video_controls::video_controls_layout_rtl(
        video_rect,
        scale,
        crate::chrome::player_is_rtl(player),
    )?;
    let file_dur_ms = source.and_then(|s| s.media_duration_ms(object_id));
    let clip_map = obj
        .clip_map(file_dur_ms)
        .unwrap_or_else(|| coursecraft_course::ClipMap::new(None, &[], file_dur_ms));
    let trim_start_ms = clip_map.effective_start_ms();
    let pos_ms = source
        .and_then(|s| s.media_position_ms(object_id))
        .unwrap_or(trim_start_ms);
    let clip_end_ms = clip_map.effective_end_ms();
    let duration_ms = clip_map.clip_length_ms();
    // Elapsed and length are clip time; a position transiently inside a
    // removed part (just before the runtime's skip lands) snaps forward
    // to the join instead of running backwards.
    let raw_elapsed = clip_map.file_to_clip_snapped_ms(pos_ms).unwrap_or(0);
    let elapsed_ms = duration_ms.map_or(raw_elapsed, |d| raw_elapsed.min(d));
    let time_text = crate::video_controls::format_time_label(elapsed_ms, duration_ms);

    Some(crate::video_controls::VideoBarView {
        object: object_id.to_owned(),
        video_rect,
        layout,
        colors,
        playing,
        muted: player.is_video_muted(object_id),
        trim_start_ms,
        clip_end_ms,
        elapsed_ms,
        duration_ms,
        clip_map,
        time_text,
        focused_control: focused,
        scale,
    })
}

/// Items for painting while live widgets are on top: the answer boxes keep their
/// frames, but the fill-in text and the matching value are drawn by the widgets
/// themselves, so they are blanked here to avoid drawing them twice.
#[cfg(test)]
pub(crate) fn without_widget_text(items: &[DrawItem]) -> std::borrow::Cow<'_, [DrawItem]> {
    blank_live_widget_text(items, &mut |_| false)
}

/// Like [`without_widget_text`], but keeps the text of items `inert` accepts: no live
/// widget is drawn for them, so the painter must draw their text.
fn blank_live_widget_text<'a>(
    items: &'a [DrawItem],
    inert: &mut dyn FnMut(&DrawItem) -> bool,
) -> std::borrow::Cow<'a, [DrawItem]> {
    let needs = items.iter().any(|i| {
        matches!(
            i.visual,
            Visual::FillIn { .. } | Visual::MatchRow { .. } | Visual::TextEntry { .. }
        )
    });
    if !needs {
        return std::borrow::Cow::Borrowed(items);
    }
    let mut out = items.to_vec();
    for item in &mut out {
        if item.dimmed || inert(item) {
            continue;
        }
        match &mut item.visual {
            Visual::FillIn {
                text, placeholder, ..
            } => {
                text.clear();
                placeholder.clear();
            }
            Visual::MatchRow { value, .. } => value.clear(),
            Visual::TextEntry {
                text, placeholder, ..
            } => {
                text.clear();
                placeholder.clear();
            }
            _ => {}
        }
    }
    std::borrow::Cow::Owned(out)
}

/// Whether `item`'s live widget must not be drawn: the question about a restart blocks every
/// widget, an open dialog layer blocks every widget outside the top dialog layer, a
/// `prevent_base_clicks` layer blocks the base slide, or a visible layer object overlaps it
/// and would sit under the widget. The painter then draws the item's own text, below the
/// layer.
pub(crate) fn widget_inert(player: &Player<'_>, items: &[DrawItem], item: &DrawItem) -> bool {
    if !matches!(
        item.visual,
        Visual::FillIn { .. } | Visual::MatchRow { .. } | Visual::TextEntry { .. }
    ) {
        return false;
    }
    if player.restart_asked() {
        return true;
    }
    if player.is_reviewing() && matches!(item.visual, Visual::MatchRow { .. }) {
        // The painted row shows the answer and its mark; a list would cover the mark.
        return true;
    }
    let Some(slide) = player.current_slide() else {
        return false;
    };
    let on_layer = |hit: &Hit| match hit {
        Hit::Object(id) => slide.object(id).is_some_and(|(_, layer)| layer.is_some()),
        _ => false,
    };
    if let Some(dialog_id) = player.active_dialog_layer_id() {
        let on_dialog = matches!(&item.hit, Hit::Object(id) if slide
            .object(id)
            .and_then(|(_, layer)| layer)
            .is_some_and(|layer| layer == dialog_id));
        return !on_dialog;
    }
    if !on_layer(&item.hit)
        && player
            .state()
            .visible_layers
            .iter()
            .any(|l| slide.layer(l).is_some_and(|l| l.prevents_base_clicks()))
    {
        return true;
    }
    if on_layer(&item.hit) {
        return false;
    }
    items.iter().any(|other| {
        other.hit != item.hit
            && on_layer(&other.hit)
            && other.opacity > 0.0
            && other.rect.intersects(item.rect)
    })
}

/// Light slide styling for the question widgets, scoped to their own `Ui`/popups.
fn apply_slide_widget_style(
    style: &mut egui::Style,
    font: &egui::FontId,
    scale: f32,
    text: Color32,
    accent: Color32,
    row_h: f32,
) {
    let light = Color32::from_rgb(0xF5, 0xF6, 0xF8);
    let border = Color32::from_rgb(0xD0, 0xD4, 0xDC);
    let [r, g, b, _] = accent.to_srgba_unmultiplied();
    let hover = Color32::from_rgba_unmultiplied(r, g, b, 40);
    let selected = Color32::from_rgba_unmultiplied(r, g, b, 70);
    style.visuals = egui::Visuals::light();
    let v = &mut style.visuals;
    v.override_text_color = Some(text);
    v.window_fill = Color32::WHITE;
    v.panel_fill = Color32::WHITE;
    v.extreme_bg_color = light;
    v.window_stroke = egui::Stroke::new(1.0, border);
    v.selection.bg_fill = selected;
    v.selection.stroke = egui::Stroke::new(1.0, text);
    v.popup_shadow = egui::Shadow::NONE;
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.bg_fill = Color32::TRANSPARENT;
        w.weak_bg_fill = Color32::TRANSPARENT;
        w.bg_stroke = egui::Stroke::NONE;
        w.fg_stroke = egui::Stroke::new(1.0, text);
        w.expansion = 0.0;
    }
    v.widgets.hovered.weak_bg_fill = hover;
    v.widgets.hovered.bg_fill = hover;
    v.widgets.active.weak_bg_fill = hover;
    v.widgets.active.bg_fill = hover;
    style.override_font_id = Some(font.clone());
    style.spacing.button_padding = egui::vec2(8.0 * scale, 0.0);
    style.spacing.interact_size.y = row_h.max(1.0);
    style.spacing.item_spacing = egui::vec2(0.0, 2.0 * scale);
}

fn show_question_widgets(
    ui: &mut Ui,
    player: &Player<'_>,
    t: &SlideTransform,
    items: &[DrawItem],
    theme: Option<&coursecraft_course::Theme>,
) -> Vec<Input> {
    let mut inputs = Vec::new();
    let Some(question) = player.current_slide().and_then(|s| s.question.as_ref()) else {
        return inputs;
    };
    // The boxes are light on every theme.
    let text = theme
        .and_then(|th| crate::color::parse_color(&th.text))
        .map_or(Color32::from_rgb(0x1F, 0x1F, 0x1F), crate::paint::box_ink);
    let accent = theme
        .and_then(|th| crate::color::parse_color(&th.accent))
        .unwrap_or_else(|| Color32::from_rgb(0x2F, 0x6F, 0xEB));
    // The style as drawn: a phone's column may make the text larger.
    let drawn = items.iter().find_map(|item| match &item.visual {
        Visual::FillIn { answer_style, .. } | Visual::MatchRow { answer_style, .. } => {
            Some(answer_style.as_ref())
        }
        _ => None,
    });
    let answer_style = drawn.unwrap_or(question.answer_style.as_ref());
    let style = WidgetStyle {
        font: crate::font::question_label_font(ui.ctx(), theme, answer_style, false, t.scale()),
        text: answer_style
            .and_then(|s| crate::color::parse_color(&s.color))
            .map_or(text, crate::paint::box_ink),
        accent,
    };
    let mut host = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(t.slide_rect())
            .id_salt("question-widgets"),
    );
    host.set_clip_rect(t.slide_rect());
    match question.kind {
        QuestionKind::FillIn
        | QuestionKind::Numeric
        | QuestionKind::ShortAnswer
        | QuestionKind::Essay => show_fill_in(&mut host, player, t, items, &style, &mut inputs),
        QuestionKind::Matching | QuestionKind::Sequence => {
            // The rows with a list; a sequence that is moved has none.
            show_matching(&mut host, player, t, items, question, &style, &mut inputs);
        }
        QuestionKind::MultipleChoice
        | QuestionKind::MultipleResponse
        | QuestionKind::TrueFalse
        | QuestionKind::WordBank
        | QuestionKind::Hotspot
        | QuestionKind::DragDrop
        | QuestionKind::Likert
        | QuestionKind::Freeform => {}
    }
    inputs
}

struct WidgetStyle {
    font: egui::FontId,
    text: Color32,
    accent: Color32,
}

fn show_fill_in(
    ui: &mut Ui,
    player: &Player<'_>,
    t: &SlideTransform,
    items: &[DrawItem],
    style: &WidgetStyle,
    inputs: &mut Vec<Input>,
) {
    let Some(item) = items
        .iter()
        .find(|i| matches!(i.visual, Visual::FillIn { .. }))
    else {
        return;
    };
    if widget_inert(player, items, item) {
        return;
    }
    let locked = player.question_locked();
    let Visual::FillIn { state, .. } = item.visual else {
        return;
    };
    let colors = crate::paint::question_row_colors(Some(&player.course().theme), state, false, 1.0);
    let active = state != Default::default();
    let text_color = if active { colors.text } else { style.text };
    let multiline = matches!(
        &item.visual,
        Visual::FillIn {
            multiline: true,
            ..
        }
    );
    let screen = t.to_screen_rect(item.rect);
    if !screen.is_positive() {
        return;
    }
    let scale = t.scale();
    let mut text = player.text_entry().to_owned();
    let font_size = style.font.size;
    apply_slide_widget_style(
        ui.style_mut(),
        &style.font,
        scale,
        style.text,
        style.accent,
        screen.height(),
    );
    let pad_x = (8.0 * scale).clamp(0.0, 127.0).round() as i8;
    let pad_y = if multiline {
        (8.0 * scale).clamp(0.0, 127.0) as i8
    } else {
        ((screen.height() - font_size * 1.3) * 0.5).clamp(0.0, 127.0) as i8
    };
    // The outline of the focus goes round the whole field, buttons included.
    let field = screen;
    let screen = crate::count_field::buttons(ui, player, field, text_color, inputs);
    let hint = egui::RichText::new(player.course().chrome_string("fillInPlaceholder"))
        .font(style.font.clone())
        .color(if active {
            colors.text
        } else {
            Color32::from_rgb(0x8A, 0x8A, 0x8A)
        });
    let edit = if multiline {
        let line = font_size * 1.3;
        let rows = if line.is_finite() && line > 0.0 {
            ((screen.height() - 16.0 * scale) / line).max(1.0) as usize
        } else {
            1
        };
        egui::TextEdit::multiline(&mut text).desired_rows(rows.max(1))
    } else {
        egui::TextEdit::singleline(&mut text)
    };
    let response = ui.put(
        screen,
        edit.id(crate::focus::fill_in_id())
            .interactive(!locked)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(pad_x, pad_y)))
            .hint_text(hint)
            .text_color(text_color)
            .desired_width(screen.width().max(0.0))
            .font(style.font.clone()),
    );
    if response.has_focus() {
        let radius = (6.0 * scale).clamp(0.0, 255.0).round() as u8;
        ui.painter().rect_stroke(
            field,
            CornerRadius::same(radius),
            egui::Stroke::new(
                (2.0 * scale).max(1.0),
                if active { colors.border } else { style.accent },
            ),
            egui::StrokeKind::Inside,
        );
    }
    if response.changed() && text != player.text_entry() {
        inputs.push(Input::TextEntered { text });
    }
}

fn show_matching(
    ui: &mut Ui,
    player: &Player<'_>,
    t: &SlideTransform,
    items: &[DrawItem],
    question: &Question,
    style: &WidgetStyle,
    inputs: &mut Vec<Input>,
) {
    let options = player.matching_options();
    let rows = question.list_rows();
    let slide_id = player
        .current_slide()
        .map(|s| s.id.as_str())
        .unwrap_or_default();
    for item in items {
        let Visual::MatchRow {
            id, value, state, ..
        } = &item.visual
        else {
            continue;
        };
        if widget_inert(player, items, item) {
            continue;
        }
        let locked = player.question_locked();
        let row = t.to_screen_rect(item.rect);
        let scale = t.scale();
        let combo_w = (row.width() * 0.46).max(1.0);
        let combo_h = (row.height() - 12.0 * scale).max(1.0);
        let combo_rect = egui::Rect::from_min_size(
            egui::pos2(row.max.x - combo_w - 8.0 * scale, row.min.y + 6.0 * scale),
            egui::vec2(combo_w, combo_h),
        );
        if !combo_rect.is_positive() {
            continue;
        }
        let current = player.match_for(id).map(str::to_owned);
        let mut pick: Option<Option<String>> = None;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(combo_rect).id_salt((
            "match-slot",
            slide_id,
            id,
        )));
        apply_slide_widget_style(
            child.style_mut(),
            &style.font,
            scale,
            style.text,
            style.accent,
            combo_h,
        );
        let colors =
            crate::paint::question_row_colors(Some(&player.course().theme), *state, false, 1.0);
        let active = *state != Default::default();
        let text_c = if active { colors.text } else { style.text };
        if active {
            let v = child.visuals_mut();
            v.override_text_color = Some(text_c);
            v.disabled_alpha = 1.0;
            for widget in [
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
                &mut v.widgets.open,
            ] {
                widget.fg_stroke.color = text_c;
                widget.weak_bg_fill = Color32::TRANSPARENT;
                widget.bg_fill = Color32::TRANSPARENT;
            }
        }
        let (popup_font, accent_c) = (style.font.clone(), style.accent);
        let combo = egui::ComboBox::from_id_salt(("match-pair", slide_id, id))
            .selected_text(value.clone())
            .truncate()
            .width(combo_w)
            .popup_style(egui::style::StyleModifier::new(move |st| {
                apply_slide_widget_style(st, &popup_font, 1.0, text_c, accent_c, 22.0);
                if active {
                    st.visuals.window_fill = colors.fill;
                    st.visuals.window_stroke.color = colors.border;
                }
                st.spacing.button_padding = egui::vec2(8.0, 3.0);
                st.spacing.item_spacing = egui::vec2(0.0, 2.0);
            }));
        if locked {
            child.disable();
        }
        let combo_response = combo
            .show_ui(&mut child, |ui| {
                let is_clear = current.is_none();
                if ui
                    .selectable_label(is_clear, player.course().chrome_string("choosePlaceholder"))
                    .clicked()
                    && !is_clear
                {
                    pick = Some(None);
                }
                for opt in &options {
                    let label = rows
                        .iter()
                        .find(|p| p.id == *opt)
                        .map(|p| player.display_text(&p.right))
                        .unwrap_or_default();
                    let selected = current.as_deref() == Some(opt.as_str());
                    if ui.selectable_label(selected, label).clicked() && !selected {
                        pick = Some(Some(opt.clone()));
                    }
                }
            })
            .response;
        if !value.is_empty() {
            combo_response.on_hover_text(value.as_str());
        }
        if let Some(right) = pick {
            inputs.push(Input::MatchSelected {
                left: id.clone(),
                right,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use coursecraft_course::Course;
    use egui::{CursorIcon, Modifiers, RawInput, vec2};

    fn run_frame(
        ctx: &egui::Context,
        view: &mut SlideView,
        player: &Player<'_>,
        events: Vec<Event>,
        time: f64,
    ) -> (Vec<Input>, CursorIcon) {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
            events,
            time: Some(time),
            ..Default::default()
        };
        let mut inputs = Vec::new();
        let mut out = ctx.run_ui(raw, |ui| {
            inputs = view.show(ui, player, None);
        });
        out.textures_delta.clear();
        (inputs, out.platform_output.cursor_icon)
    }

    #[test]
    fn gb_07_interactive_group_hit_hover_stability_and_cursor() {
        let raw = serde_json::json!({
            "schema_version": 1,
            "id": "c-gb-07",
            "title": "GB-07 Hit Hover Stability & Cursor",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "groups": [{
                        "id": "g-btn",
                        "name": "Next Card",
                        "interactive": true
                    }],
                    "objects": [
                        {
                            "id": "m-a",
                            "name": "Member A",
                            "group": "g-btn",
                            "frame": { "x": 100, "y": 100, "w": 100, "h": 80 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#224488" }
                        },
                        {
                            "id": "m-b",
                            "name": "Member B",
                            "group": "g-btn",
                            "frame": { "x": 200, "y": 100, "w": 100, "h": 80 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3366AA" }
                        },
                        {
                            "id": "m-c",
                            "name": "Member C",
                            "group": "g-btn",
                            "frame": { "x": 300, "y": 100, "w": 100, "h": 80 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#4488CC" }
                        },
                        {
                            "id": "btn-disable",
                            "name": "Disable",
                            "frame": { "x": 100, "y": 300, "w": 120, "h": 50 },
                            "kind": { "type": "button", "label": "Disable" }
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "btn-disable" },
                            "action": { "action": "change_state", "object": "g-btn", "state": "disabled" }
                        }
                    ]
                }]
            }]
        });
        let course: Course = serde_json::from_value(raw).expect("valid course");
        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);

        let ctx = egui::Context::default();
        let mut view = SlideView::new();

        // Moving pointer onto A -> B -> C emits exactly ONE HoverStart and ZERO intermediate HoverEnd/HoverStart.
        let (in_a, cur_a) = run_frame(
            &ctx,
            &mut view,
            &player,
            vec![Event::PointerMoved(egui::pos2(150.0, 140.0))],
            0.1,
        );
        assert_eq!(
            in_a,
            vec![Input::HoverStart {
                object: "g-btn".to_owned()
            }]
        );
        assert_eq!(cur_a, CursorIcon::PointingHand);

        let (in_b, cur_b) = run_frame(
            &ctx,
            &mut view,
            &player,
            vec![Event::PointerMoved(egui::pos2(250.0, 140.0))],
            0.2,
        );
        assert!(
            in_b.is_empty(),
            "moving member A -> B must not flicker hover events: {in_b:?}"
        );
        assert_eq!(cur_b, CursorIcon::PointingHand);

        let (in_c, cur_c) = run_frame(
            &ctx,
            &mut view,
            &player,
            vec![Event::PointerMoved(egui::pos2(350.0, 140.0))],
            0.3,
        );
        assert!(
            in_c.is_empty(),
            "moving member B -> C must not flicker hover events: {in_c:?}"
        );
        assert_eq!(cur_c, CursorIcon::PointingHand);

        // Press on member A and release on member C emits ONE Click { object: "g-btn" }.
        let (in_press_release, _) = run_frame(
            &ctx,
            &mut view,
            &player,
            vec![
                Event::PointerMoved(egui::pos2(150.0, 140.0)),
                Event::PointerButton {
                    pos: egui::pos2(150.0, 140.0),
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
                Event::PointerMoved(egui::pos2(350.0, 140.0)),
                Event::PointerButton {
                    pos: egui::pos2(350.0, 140.0),
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ],
            0.4,
        );
        assert_eq!(
            in_press_release,
            vec![Input::Click {
                object: "g-btn".to_owned()
            }]
        );

        // Direct hover_cursor_icon checks over all 3 members while enabled.
        let items = crate::compose::compose(&player);
        for x in [150.0, 250.0, 350.0] {
            assert_eq!(
                hover_cursor_icon(&player, &items, &[], egui::pos2(x, 140.0)),
                Some(CursorIcon::PointingHand)
            );
        }

        // Disabled group yields None (default cursor) over every member.
        player.handle(&Input::Click {
            object: "btn-disable".to_owned(),
        });
        assert_eq!(player.object_state("g-btn"), Some("disabled"));
        let disabled_items = crate::compose::compose(&player);
        for x in [150.0, 250.0, 350.0] {
            assert_eq!(
                hover_cursor_icon(&player, &disabled_items, &[], egui::pos2(x, 140.0)),
                None
            );
        }
    }

    #[test]
    fn m54_i06_pointer_gone_clears_value_drag() {
        let raw = serde_json::json!({
            "schema_version": 1,
            "id": "c-m54-i06-drag",
            "title": "I-06 Slider PointerGone",
            "slide_size": { "w": 1280, "h": 720 },
            "variables": [{ "name": "vol", "value": 0.0 }],
            "scenes": [{
                "id": "scene-1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "objects": [{
                        "id": "slider_1",
                        "name": "Slider 1",
                        "frame": { "x": 100, "y": 100, "w": 400, "h": 40 },
                        "kind": {
                            "type": "slider",
                            "variable": "vol",
                            "min": 0.0,
                            "max": 100.0,
                            "step": 1.0
                        }
                    }]
                }]
            }]
        });
        let course: Course = serde_json::from_value(raw).expect("valid course");
        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);

        let items = crate::compose::compose(&player);
        let t = SlideTransform::fit(
            Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0)),
            course.slide_size,
        )
        .expect("transform");
        let mut pointer = PointerState::default();
        let covered = |_: Pos2| false;

        let start = Pos2::new(120.0, 120.0);
        let out = pointer.handle_events(
            &[
                Event::PointerMoved(start),
                Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
            &t,
            &items,
            &covered,
        );
        assert!(
            pointer.value_drag.is_some(),
            "pressing slider must start value_drag; got {out:?}"
        );

        let _ = pointer.handle_events(&[Event::PointerGone], &t, &items, &covered);
        assert!(
            pointer.value_drag.is_none(),
            "PointerGone must clear value_drag"
        );

        let after = pointer.handle_events(
            &[Event::PointerMoved(Pos2::new(450.0, 120.0))],
            &t,
            &items,
            &covered,
        );
        assert!(
            !after
                .iter()
                .any(|input| matches!(input, Input::SetInputValue { .. })),
            "PointerMoved after PointerGone must not emit SetInputValue"
        );
    }

    #[test]
    fn m105_b2_blocked_pointer_starts_no_gesture_and_cancel_forgets_one() {
        // H4: while host chrome owns the pointer (placing a review pin),
        // pressing and dragging over a slider emits nothing and starts no
        // value drag; and a gesture begun before the block cancels clean.
        let raw = serde_json::json!({
            "schema_version": 1,
            "id": "c-b2-blocked",
            "title": "Blocked pointer",
            "slide_size": { "w": 1280, "h": 720 },
            "variables": [{ "name": "vol", "value": 0.0 }],
            "scenes": [{
                "id": "scene-1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "objects": [{
                        "id": "slider_1",
                        "name": "Slider 1",
                        "frame": { "x": 100, "y": 100, "w": 400, "h": 40 },
                        "kind": {
                            "type": "slider",
                            "variable": "vol",
                            "min": 0.0,
                            "max": 100.0,
                            "step": 1.0
                        }
                    }]
                }]
            }]
        });
        let course: Course = serde_json::from_value(raw).expect("valid course");
        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);

        let items = crate::compose::compose(&player);
        let t = SlideTransform::fit(
            Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0)),
            course.slide_size,
        )
        .expect("transform");
        let covered = |_: Pos2| false;
        let press_and_drag = [
            Event::PointerMoved(Pos2::new(120.0, 120.0)),
            Event::PointerButton {
                pos: Pos2::new(120.0, 120.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerMoved(Pos2::new(450.0, 120.0)),
            Event::PointerButton {
                pos: Pos2::new(450.0, 120.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ];

        let mut pointer = PointerState {
            pointer_blocked: true,
            word_bank_pick: Some(2),
            ..Default::default()
        };
        let out = pointer.handle_events(&press_and_drag, &t, &items, &covered);
        assert!(out.is_empty(), "blocked pointer emits no inputs: {out:?}");
        assert!(pointer.value_drag.is_none(), "no slider drag starts");
        assert!(pointer.drag.is_none(), "no item drag starts");

        // Unblocked, the same press starts the drag; cancelling the
        // gesture (a pin took the release) forgets it and the picked word.
        pointer.pointer_blocked = false;
        let started = pointer.handle_events(&press_and_drag[..2], &t, &items, &covered);
        assert!(
            pointer.value_drag.is_some(),
            "press starts drag: {started:?}"
        );
        pointer.cancel_pointer_gesture();
        assert!(pointer.value_drag.is_none());
        assert!(pointer.word_bank_pick.is_none(), "picked word forgotten");
        let after = pointer.handle_events(&press_and_drag[2..], &t, &items, &covered);
        assert!(
            !after
                .iter()
                .any(|input| matches!(input, Input::SetInputValue { .. })),
            "a cancelled gesture commits nothing on release"
        );
    }

    #[test]
    fn m105_b2_pointer_blocked_swallows_quiz_choice_and_hotspot_clicks() {
        let mc_course: Course = serde_json::from_value(serde_json::json!({
            "schema_version": 1,
            "id": "m105-b2-mc-block",
            "title": "MC Block",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Quiz",
                    "objects": [],
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "Pick one",
                        "choices": [
                            { "id": "a", "text": "Alpha", "correct": true },
                            { "id": "b", "text": "Beta", "correct": false }
                        ]
                    }
                }]
            }]
        }))
        .expect("mc course");
        let mut mc_player = Player::new(&mc_course).expect("player");
        mc_player.handle(&Input::Start);
        let mc_items = crate::compose(&mc_player);
        let choice_rect = mc_items
            .iter()
            .find(|it| matches!(it.hit, Hit::Choice(ref id) if id == "a"))
            .expect("choice a")
            .rect;
        let t = SlideTransform::fit(
            Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0)),
            mc_course.slide_size,
        )
        .expect("transform");
        let choice_pos = t.to_screen_pos(choice_rect.center());
        let click = |pos: Pos2| {
            [
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ]
        };
        let covered = |_: Pos2| false;

        let mut blocked = PointerState {
            pointer_blocked: true,
            ..Default::default()
        };
        let blocked_out = blocked.handle_events(&click(choice_pos), &t, &mc_items, &covered);
        assert!(
            blocked_out.is_empty(),
            "blocked pointer must not select quiz choice: {blocked_out:?}"
        );
        let mut unblocked = PointerState::default();
        let unblocked_out = unblocked.handle_events(&click(choice_pos), &t, &mc_items, &covered);
        assert!(
            unblocked_out
                .iter()
                .any(|i| matches!(i, Input::SelectChoice { choice } if choice == "a")),
            "unblocked click must select choice a: {unblocked_out:?}"
        );

        let hs_course: Course = serde_json::from_value(serde_json::json!({
            "schema_version": 1,
            "id": "m105-b2-hs-block",
            "title": "Hotspot Block",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Hotspot",
                    "objects": [{
                        "id": "photo",
                        "kind": { "type": "image", "src": "x.png", "alt": "x" },
                        "frame": { "x": 50.0, "y": 150.0, "w": 400.0, "h": 300.0 }
                    }],
                    "question": {
                        "kind": "hotspot",
                        "prompt": "Click the target",
                        "choices": [],
                        "hotspot_image": "photo",
                        "markers": 1,
                        "regions": [
                            { "id": "h1", "shape": "rect", "x": 100.0, "y": 200.0, "w": 200.0, "h": 120.0, "correct": true }
                        ]
                    }
                }]
            }]
        }))
        .expect("hotspot course");
        let mut hs_player = Player::new(&hs_course).expect("player");
        hs_player.handle(&Input::Start);
        let hs_items = crate::compose(&hs_player);
        let hs_pos = t.to_screen_pos(Pos2::new(200.0, 260.0));

        let mut hs_blocked = PointerState {
            pointer_blocked: true,
            ..Default::default()
        };
        let hs_blocked_out = hs_blocked.handle_events(&click(hs_pos), &t, &hs_items, &covered);
        assert!(
            hs_blocked_out.is_empty(),
            "blocked pointer must not click hotspot: {hs_blocked_out:?}"
        );
        let mut hs_unblocked = PointerState::default();
        let hs_unblocked_out = hs_unblocked.handle_events(&click(hs_pos), &t, &hs_items, &covered);
        assert!(
            hs_unblocked_out
                .iter()
                .any(|i| matches!(i, Input::HotspotClicked { .. })),
            "unblocked click must click hotspot: {hs_unblocked_out:?}"
        );
    }

    #[test]
    fn m54_i06_text_buffers_are_isolated_by_slide_id() {
        let raw = serde_json::json!({
            "schema_version": 1,
            "id": "c-m54-i06-text",
            "title": "I-06 Text Buffers",
            "slide_size": { "w": 1280, "h": 720 },
            "variables": [{ "name": "txt", "value": "" }],
            "scenes": [{
                "id": "scene-1",
                "title": "Scene 1",
                "slides": [
                    {
                        "id": "s1",
                        "title": "Slide 1",
                        "objects": [{
                            "id": "input_1",
                            "name": "Input 1",
                            "frame": { "x": 100, "y": 100, "w": 300, "h": 48 },
                            "kind": { "type": "text_entry", "variable": "txt", "placeholder": "Enter" }
                        }]
                    },
                    {
                        "id": "s2",
                        "title": "Slide 2",
                        "objects": [{
                            "id": "input_1",
                            "name": "Input 1",
                            "frame": { "x": 100, "y": 100, "w": 300, "h": 48 },
                            "kind": { "type": "text_entry", "variable": "txt", "placeholder": "Enter" }
                        }]
                    }
                ]
            }]
        });
        let course: Course = serde_json::from_value(raw).expect("valid course");
        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);

        let ctx = egui::Context::default();
        let mut view = SlideView::new();
        view.text_buffers.insert(
            ("s1".to_owned(), "input_1".to_owned()),
            "secret from slide 1".to_owned(),
        );

        player.handle(&Input::GoTo {
            slide: "s2".to_owned(),
        });
        let (inputs, _) = run_frame(&ctx, &mut view, &player, Vec::new(), 0.1);
        assert!(
            !inputs.iter().any(|input| matches!(
                input,
                Input::SetInputValue {
                    object,
                    value: Value::Text(text),
                } if object == "input_1" && text == "secret from slide 1"
            )),
            "uncommitted buffer from s1 must not commit or leak into s2"
        );
        assert!(
            !view
                .text_buffers
                .contains_key(&("s1".to_owned(), "input_1".to_owned())),
            "leaving s1 must drop s1's stale uncommitted buffer"
        );
    }
}

/// Paint a slide transition between `from_items` (`from_bg`) and `to_items` (`to_bg`)
/// at normalized progress `progress` (`0.0..=1.0`).
#[allow(clippy::too_many_arguments)]
pub fn paint_transition(
    painter: &egui::Painter,
    t: &SlideTransform,
    transition: &coursecraft_course::Transition,
    progress: f32,
    slide_size: coursecraft_course::Size,
    theme: Option<&coursecraft_course::Theme>,
    from_bg: Option<&Color>,
    from_items: &[DrawItem],
    to_bg: Option<&Color>,
    to_items: &[DrawItem],
    to_highlight: Highlight,
    media: Option<(&mut MediaCache, &dyn MediaSource)>,
) {
    let p = if progress.is_finite() {
        progress.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let sample = coursecraft_logic::animation::sample_transition(transition, p, slide_size);
    paint_transition_sample(
        painter,
        t,
        &sample,
        theme,
        from_bg,
        from_items,
        to_bg,
        to_items,
        to_highlight,
        media,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_transition_sample(
    painter: &egui::Painter,
    t: &SlideTransform,
    sample: &coursecraft_logic::animation::TransitionSample,
    theme: Option<&coursecraft_course::Theme>,
    from_bg: Option<&Color>,
    from_items: &[DrawItem],
    to_bg: Option<&Color>,
    to_items: &[DrawItem],
    to_highlight: Highlight,
    mut media: Option<(&mut MediaCache, &dyn MediaSource)>,
) {
    let slide_painter = painter.with_clip_rect(painter.clip_rect().intersect(t.slide_rect()));
    if let Some([r, g, b]) = sample.backdrop {
        slide_painter.rect_filled(
            t.slide_rect(),
            CornerRadius::ZERO,
            Color32::from_rgb(r, g, b),
        );
    }
    if sample.prev_on_top {
        paint_transition_slide(
            &slide_painter,
            t,
            theme,
            to_bg,
            to_items,
            to_highlight,
            media.as_mut().map(|(c, s)| (&mut **c, *s)),
            &sample.next,
        );
        paint_transition_slide(
            &slide_painter,
            t,
            theme,
            from_bg,
            from_items,
            Highlight::default(),
            media,
            &sample.prev,
        );
    } else {
        paint_transition_slide(
            &slide_painter,
            t,
            theme,
            from_bg,
            from_items,
            Highlight::default(),
            media.as_mut().map(|(c, s)| (&mut **c, *s)),
            &sample.prev,
        );
        paint_transition_slide(
            &slide_painter,
            t,
            theme,
            to_bg,
            to_items,
            to_highlight,
            media,
            &sample.next,
        );
    }
}

/// Paint one slide of a transition (M46 phase 8): its background and items moved by the
/// look's offset; scale, fade and the reveal mask go through the mesh pass.
#[allow(clippy::too_many_arguments)]
fn paint_transition_slide(
    painter: &egui::Painter,
    t: &SlideTransform,
    theme: Option<&coursecraft_course::Theme>,
    bg: Option<&Color>,
    items: &[DrawItem],
    highlight: Highlight,
    media: Option<(&mut MediaCache, &dyn MediaSource)>,
    look: &coursecraft_logic::SlideLook,
) {
    if look.alpha <= 0.0 {
        return;
    }
    if look.only_moves() {
        paint::paint_background(painter, t, theme, bg, look.offset);
        paint::paint_items(painter, t, items, highlight, media, theme, bg, look.offset);
        return;
    }
    let marker = painter.add(egui::Shape::Noop);
    paint::paint_background(painter, t, theme, bg, look.offset);
    paint::paint_items(painter, t, items, highlight, media, theme, bg, look.offset);
    let k = t.scale();
    let slide = t
        .slide_rect()
        .translate(egui::vec2(look.offset.0 * k, look.offset.1 * k));
    let to_screen = |(x, y): (f32, f32)| {
        egui::pos2(
            slide.min.x + x * slide.width(),
            slide.min.y + y * slide.height(),
        )
    };
    let mut polys: Option<Vec<Vec<Pos2>>> = look.mask.as_ref().map(|m| {
        m.polys()
            .iter()
            .map(|p| p.0.iter().copied().map(to_screen).collect())
            .collect()
    });
    if polys.is_none()
        && let Some(c) = look.clip
    {
        polys = Some(vec![
            [
                (c.min_x, c.min_y),
                (c.max_x, c.min_y),
                (c.max_x, c.max_y),
                (c.min_x, c.max_y),
            ]
            .into_iter()
            .map(to_screen)
            .collect(),
        ]);
    }
    let post = crate::mesh_post::MeshPost {
        centre: slide.center(),
        scale: (look.scale, look.scale),
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        offset: egui::Vec2::ZERO,
        mask: polys.as_deref(),
        tint: None,
        opacity: look.alpha,
    };
    paint::transform_painted_shapes(painter, marker, &post);
}

#[cfg(test)]
mod transition_paint_tests {
    use super::*;
    use coursecraft_logic::{ConvexPoly, Mask, SlideLook};

    fn render(look: &SlideLook) -> crate::offscreen::RgbaImage {
        crate::offscreen::render_ui(
            200,
            100,
            1.0,
            |_| {},
            |ctx| {
                let painter = ctx.layer_painter(egui::LayerId::background());
                let Some(t) = SlideTransform::fit(
                    Rect::from_min_size(Pos2::ZERO, egui::vec2(200.0, 100.0)),
                    coursecraft_course::Size { w: 200, h: 100 },
                ) else {
                    return;
                };
                let red = Color("#FF0000".into());
                paint_transition_slide(
                    &painter,
                    &t,
                    None,
                    Some(&red),
                    &[],
                    Highlight::default(),
                    None,
                    look,
                );
            },
        )
        .expect("render")
    }

    fn px(img: &crate::offscreen::RgbaImage, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * img.width + x) * 4) as usize;
        [
            img.pixels[i],
            img.pixels[i + 1],
            img.pixels[i + 2],
            img.pixels[i + 3],
        ]
    }

    #[test]
    fn a_mask_reveals_only_its_part_of_the_new_slide() {
        let look = SlideLook {
            mask: Some(Mask::new(vec![ConvexPoly::rect(0.0, 0.0, 0.5, 1.0)])),
            ..SlideLook::REST
        };
        let img = render(&look);
        assert_eq!(px(&img, 50, 50)[..3], [255, 0, 0]);
        assert_ne!(px(&img, 150, 50)[..3], [255, 0, 0]);
    }

    #[test]
    fn alpha_fades_the_whole_slide_and_zero_draws_nothing() {
        let half = render(&SlideLook {
            alpha: 0.5,
            ..SlideLook::REST
        });
        let [r, g, _, _] = px(&half, 100, 50);
        assert!(r > 200 && g > 90 && g < 160, "half red over white: {r} {g}");
        let none = render(&SlideLook {
            alpha: 0.0,
            ..SlideLook::REST
        });
        assert_ne!(px(&none, 100, 50)[..3], [255, 0, 0]);
    }

    #[test]
    fn paint_transition_clips_to_slide_rect_and_handles_nan_progress() {
        let img = crate::offscreen::render_ui(
            240,
            140,
            1.0,
            |_| {},
            |ctx| {
                let painter = ctx.layer_painter(egui::LayerId::background());
                let Some(t) = SlideTransform::fit(
                    Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(200.0, 100.0)),
                    coursecraft_course::Size { w: 200, h: 100 },
                ) else {
                    return;
                };
                let trans = coursecraft_course::Transition {
                    effect: coursecraft_course::TransitionEffect::Push {
                        from: coursecraft_course::Direction::Right,
                    },
                    duration_ms: 600,
                };
                let red = Color("#FF0000".into());
                let blue = Color("#0000FF".into());
                paint_transition(
                    &painter,
                    &t,
                    &trans,
                    0.5,
                    coursecraft_course::Size { w: 200, h: 100 },
                    None,
                    Some(&red),
                    &[],
                    Some(&blue),
                    &[],
                    Highlight::default(),
                    None,
                );
            },
        )
        .expect("render");
        // Inside slide_rect: left half is previous red, right half is next blue.
        assert_eq!(px(&img, 60, 70)[..3], [255, 0, 0]);
        assert_eq!(px(&img, 180, 70)[..3], [0, 0, 255]);
        // Outside slide_rect: untouched white pasteboard.
        assert_ne!(px(&img, 5, 70)[..3], [255, 0, 0]);
        assert_ne!(px(&img, 235, 70)[..3], [0, 0, 255]);

        // NaN progress settles cleanly to the end state (next slide).
        let nan_img = crate::offscreen::render_ui(
            200,
            100,
            1.0,
            |_| {},
            |ctx| {
                let painter = ctx.layer_painter(egui::LayerId::background());
                let Some(t) = SlideTransform::fit(
                    Rect::from_min_size(Pos2::ZERO, egui::vec2(200.0, 100.0)),
                    coursecraft_course::Size { w: 200, h: 100 },
                ) else {
                    return;
                };
                let trans = coursecraft_course::Transition {
                    effect: coursecraft_course::TransitionEffect::Fade,
                    duration_ms: 600,
                };
                let red = Color("#FF0000".into());
                let blue = Color("#0000FF".into());
                paint_transition(
                    &painter,
                    &t,
                    &trans,
                    f32::NAN,
                    coursecraft_course::Size { w: 200, h: 100 },
                    None,
                    Some(&red),
                    &[],
                    Some(&blue),
                    &[],
                    Highlight::default(),
                    None,
                );
            },
        )
        .expect("render nan");
        assert_eq!(px(&nan_img, 100, 50)[..3], [0, 0, 255]);
    }
}

#[cfg(test)]
mod neon_player_tests {
    use super::*;
    use coursecraft_course::Course;
    use serde_json::json;

    fn course(slides: serde_json::Value, variables: serde_json::Value) -> &'static Course {
        let course = Course::from_json(
            &json!({
                "schema_version": 1,
                "id": "neon-view",
                "title": "Neon View",
                "variables": variables,
                "scenes": [{ "id": "sc", "title": "Scene", "slides": slides }]
            })
            .to_string(),
        )
        .expect("valid course");
        Box::leak(Box::new(course))
    }

    fn started(course: &'static Course) -> Player<'static> {
        let mut player = Player::new(course).expect("player");
        player.handle(&Input::Start);
        player
    }

    fn frame(ctx: &egui::Context, view: &mut SlideView, player: &Player<'_>, time: f64) {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 720.0))),
            time: Some(time),
            ..Default::default()
        };
        let full = ctx.run_ui(raw, |ui| {
            let _ = view.show(ui, player, None);
        });
        full.drop_without_applying_deltas();
    }

    fn mid(a: Pos2, b: Pos2) -> Pos2 {
        egui::pos2((a.x + b.x) * 0.5, (a.y + b.y) * 0.5)
    }

    #[test]
    fn n27_slider_values_follow_rotation_and_flip() {
        for (rotation, flip_h) in [(90.0, false), (0.0, true), (180.0, false)] {
            let course = course(
                json!([{ "id": "s1", "title": "S", "objects": [{
                    "id": "input",
                    "kind": { "type": "slider", "variable": "n", "min": 0, "max": 100, "step": 10 },
                    "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 100.0 },
                    "rotation": rotation, "flip_h": flip_h
                }] }]),
                json!([{ "name": "n", "value": 0 }]),
            );
            let player = started(course);
            let items = crate::compose::compose(&player);
            let item = items
                .iter()
                .find(|i| i.hit == Hit::Object("input".into()))
                .expect("slider");
            // The painted left and right edges of the slider, wherever they ended up.
            let corners = crate::compose::item_corners(item);
            let left = mid(corners[0], corners[3]);
            let right = mid(corners[1], corners[2]);
            assert_eq!(
                input_value_at(item, left),
                Some(Value::Number(0.0)),
                "left edge, rotation {rotation}, flip {flip_h}"
            );
            assert_eq!(
                input_value_at(item, right),
                Some(Value::Number(100.0)),
                "right edge, rotation {rotation}, flip {flip_h}"
            );
        }
    }

    #[test]
    fn n32_closing_a_lightbox_runs_no_transition_and_a_plain_slide_ends_one() {
        let course = course(
            json!([
                { "id": "a", "title": "A",
                  "transition": { "type": "fade", "duration_ms": 1000 },
                  "objects": [{ "id": "open", "kind": { "type": "button", "label": "Open" },
                                "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 } }],
                  "triggers": [{ "action": { "action": "lightbox_slide", "slide": "box" },
                                 "when": { "event": "click", "object": "open" } }] },
                { "id": "box", "title": "Box", "objects": [] },
                { "id": "b", "title": "B",
                  "transition": { "type": "fade", "duration_ms": 1000 }, "objects": [] },
                { "id": "c", "title": "C", "objects": [] }
            ]),
            json!([]),
        );
        let mut player = started(course);
        let ctx = egui::Context::default();
        let mut view = SlideView::new();
        let mut time = 0.0;
        let mut next = |view: &mut SlideView, player: &Player<'_>| {
            time += 0.1;
            frame(&ctx, view, player, time);
        };
        next(&mut view, &player);
        player.handle(&Input::Click {
            object: "open".into(),
        });
        assert!(player.lightbox_open());
        next(&mut view, &player);
        next(&mut view, &player);
        player.handle(&Input::CloseLightbox);
        next(&mut view, &player);
        assert!(
            view.active_transition.is_none(),
            "closing the lightbox is not a slide change"
        );

        player.handle(&Input::Jump { slide: "b".into() });
        next(&mut view, &player);
        assert!(view.active_transition.is_some(), "b has a transition");
        player.handle(&Input::Jump { slide: "c".into() });
        next(&mut view, &player);
        assert!(
            view.active_transition.is_none(),
            "c has none, so b's transition must not keep running"
        );
    }

    fn modal_course() -> &'static Course {
        course(
            json!([{ "id": "s1", "title": "S",
              "objects": [
                { "id": "open", "kind": { "type": "button", "label": "Open" },
                  "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 } },
                { "id": "entry", "kind": { "type": "text_entry", "variable": "t" },
                  "frame": { "x": 100.0, "y": 100.0, "w": 300.0, "h": 40.0 } },
                { "id": "dragme", "kind": { "type": "button", "label": "Drag" },
                  "frame": { "x": 500.0, "y": 300.0, "w": 100.0, "h": 40.0 },
                  "drag": { "targets": ["zone"] } },
                { "id": "off", "initial_state": "disabled",
                  "states": [{ "name": "disabled" }],
                  "kind": { "type": "button", "label": "Off" },
                  "frame": { "x": 500.0, "y": 400.0, "w": 100.0, "h": 40.0 },
                  "drag": { "targets": ["zone"] } },
                { "id": "zone", "kind": { "type": "button", "label": "Zone" },
                  "frame": { "x": 700.0, "y": 300.0, "w": 100.0, "h": 100.0 } },
                { "id": "vid", "kind": { "type": "video", "src": "v.mp4", "autoplay": false },
                  "frame": { "x": 0.0, "y": 300.0, "w": 200.0, "h": 100.0 } },
                { "id": "dead", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                  "frame": { "x": 0.0, "y": 500.0, "w": 100.0, "h": 40.0 } },
                { "id": "live", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                  "frame": { "x": 200.0, "y": 500.0, "w": 100.0, "h": 40.0 } }
              ],
              "layers": [
                { "id": "modal", "name": "Modal", "prevent_base_clicks": true,
                  "objects": [{ "id": "modal-box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                                "frame": { "x": 50.0, "y": 50.0, "w": 400.0, "h": 200.0 } }] },
                { "id": "toast", "name": "Toast",
                  "objects": [{ "id": "toast-box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                                "frame": { "x": 150.0, "y": 90.0, "w": 100.0, "h": 60.0 } }] }
              ],
              "triggers": [
                { "when": { "event": "click", "object": "open" },
                  "action": { "action": "show_layer", "layer": "modal" } },
                { "when": { "event": "click", "object": "dead" }, "disabled": true,
                  "action": { "action": "show_layer", "layer": "toast" } },
                { "when": { "event": "click", "object": "live" },
                  "action": { "action": "show_layer", "layer": "toast" } }
              ] }]),
            json!([{ "name": "t", "value": "" }]),
        )
    }

    fn text_entry_inert(player: &Player<'_>) -> bool {
        let items = crate::compose::compose(player);
        let item = items
            .iter()
            .find(|i| matches!(i.visual, Visual::TextEntry { .. }))
            .expect("text entry item");
        widget_inert(player, &items, item)
    }

    #[test]
    fn n7_live_widgets_stay_inert_under_modal_and_overlapping_layers() {
        let mut player = started(modal_course());
        assert!(!text_entry_inert(&player));
        player.handle(&Input::Click {
            object: "open".into(),
        });
        assert!(text_entry_inert(&player), "modal layer blocks the base");

        // A layer that does not block clicks still covers the field where they overlap.
        let mut player = started(modal_course());
        player.handle(&Input::Click {
            object: "live".into(),
        });
        assert!(text_entry_inert(&player), "toast overlaps the field");
    }

    #[test]
    fn n33_draggable_specs_skip_disabled_and_modal_blocked_objects() {
        let mut player = started(modal_course());
        let ids = |specs: Vec<(String, Vec<String>)>| -> Vec<String> {
            specs.into_iter().map(|(id, _)| id).collect()
        };
        assert_eq!(ids(open_draggable_specs(&player)), vec!["dragme"]);
        player.handle(&Input::Click {
            object: "open".into(),
        });
        assert!(ids(open_draggable_specs(&player)).is_empty());
    }

    #[test]
    fn n33_cursor_ignores_disabled_triggers_and_covers_videos() {
        let player = started(modal_course());
        assert!(!is_object_clickable(&player, "dead"));
        assert!(is_object_clickable(&player, "live"));
        assert!(is_object_clickable(&player, "vid"));
    }

    #[test]
    fn matching_dropdown_opens_and_selects_in_player_frame() {
        use egui::{Key, Modifiers, RawInput, vec2};
        let json = include_str!("../../../examples/feature-tour/course.json");
        let course = Course::from_json(json).expect("valid feature-tour course");
        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);
        player.handle(&Input::Jump {
            slide: "q-match".into(),
        });

        let ctx = egui::Context::default();
        crate::install_fonts(&ctx);
        let mut frame = crate::player_frame::PlayerFrame::new();
        let mut view = SlideView::new();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
        let mut time = 0.0_f64;

        let mut step =
            |events: Vec<Event>, player: &mut Player<'_>| -> Vec<egui::epaint::ClippedShape> {
                time += 0.1;
                let raw = RawInput {
                    screen_rect: Some(screen),
                    events,
                    time: Some(time),
                    ..Default::default()
                };
                let mut inputs = Vec::new();
                let out = ctx.run_ui(raw, |ui| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ui, |ui| {
                            let fo = frame.show(ui, player, &mut view, None);
                            inputs = fo.inputs;
                        });
                });
                let shapes = out.shapes.clone();
                out.drop_without_applying_deltas();
                for input in inputs {
                    player.handle(&input);
                }
                shapes
            };

        // Let the 600 ms slide transition finish so live widgets are active.
        for _ in 0..10 {
            step(vec![], &mut player);
        }

        fn find_texts(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Vec<(usize, Pos2)> {
            fn walk(
                shape: &egui::epaint::Shape,
                needle: &str,
                idx: usize,
                out: &mut Vec<(usize, Pos2)>,
            ) {
                match shape {
                    egui::epaint::Shape::Text(t) if t.galley.text() == needle => {
                        out.push((idx, t.visual_bounding_rect().center()));
                    }
                    egui::epaint::Shape::Vec(v) => {
                        for s in v {
                            walk(s, needle, idx, out);
                        }
                    }
                    _ => {}
                }
            }
            let mut out = Vec::new();
            for (idx, clipped) in shapes.iter().enumerate() {
                walk(&clipped.shape, needle, idx, &mut out);
            }
            out
        }

        let click = |pos: Pos2,
                     step: &mut dyn FnMut(
            Vec<Event>,
            &mut Player<'_>,
        ) -> Vec<egui::epaint::ClippedShape>,
                     player: &mut Player<'_>| {
            step(
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    },
                ],
                player,
            );
            step(
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    },
                ],
                player,
            );
        };

        let shapes = step(vec![], &mut player);
        let chooses = find_texts(&shapes, crate::compose::MATCH_PLACEHOLDER);
        assert_eq!(chooses.len(), 3, "expected 3 matching Choose… controls");

        // Open row 2's dropdown first; pressing ArrowDown while it is open must NOT
        // silently change row 1 via FocusManager.
        click(chooses[1].1, &mut step, &mut player);
        let open_row2 = step(vec![], &mut player);
        assert!(egui::Popup::is_any_open(&ctx), "row 2 dropdown must open");
        step(
            vec![Event::Key {
                key: Key::ArrowDown,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            &mut player,
        );
        step(vec![], &mut player);
        assert_eq!(
            player.match_for("p1"),
            None,
            "ArrowDown while row 2's dropdown is open must not mutate row 1"
        );
        let row2_opt = find_texts(&open_row2, "Changes how an object looks")
            .pop()
            .expect("row 2 option in open popup")
            .1;
        click(row2_opt, &mut step, &mut player);
        step(vec![], &mut player);
        assert_eq!(player.match_for("p2"), Some("p2"));

        // Open row 1's dropdown, verify it paints above the slide prompt, and select p1.
        click(chooses[0].1, &mut step, &mut player);
        let open_row1 = step(vec![], &mut player);
        let prompt_idx = find_texts(&open_row1, "Match each feature to what it does.")
            .first()
            .expect("prompt")
            .0;
        let (opt_idx, opt_pos) = find_texts(&open_row1, "Runs an action when something happens")
            .pop()
            .expect("p1 option");
        assert!(
            opt_idx > prompt_idx,
            "matching popup must paint above the slide in PlayerFrame"
        );
        click(opt_pos, &mut step, &mut player);
        step(vec![], &mut player);
        assert_eq!(player.match_for("p1"), Some("p1"));
    }
}

#[cfg(test)]
mod s6_prevent_base_tests {
    use super::*;
    use coursecraft_course::Course;
    use serde_json::json;

    fn quiz() -> &'static Course {
        let button = |id: &str, x: f32| {
            json!({ "id": id, "kind": { "type": "button", "label": id },
                "frame": { "x": x, "y": 600.0, "w": 100.0, "h": 40.0 } })
        };
        let course = Course::from_json(
            &json!({
                "schema_version": 1, "id": "s6-view", "title": "S6",
                "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
                    "id": "s1", "title": "Quiz",
                    "objects": [
                        button("open", 0.0),
                        { "id": "card", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                          "frame": { "x": 0.0, "y": 100.0, "w": 40.0, "h": 40.0 } },
                        { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                          "frame": { "x": 400.0, "y": 100.0, "w": 80.0, "h": 80.0 } }
                    ],
                    "question": { "kind": "drag_drop", "prompt": "P", "points": 10, "attempts": 2,
                        "choices": [], "drag_items": [{ "item": "card", "target": "box" }],
                        "drop_targets": ["box"] },
                    "layers": [{ "id": "modal", "name": "Modal", "prevent_base_clicks": true,
                        "objects": [button("close", 200.0)],
                        "triggers": [{ "action": { "action": "hide_layer", "layer": "modal" },
                            "when": { "event": "click", "object": "close" } }] }],
                    "triggers": [{ "action": { "action": "show_layer", "layer": "modal" },
                        "when": { "event": "click", "object": "open" } }]
                }] }]
            })
            .to_string(),
        )
        .expect("valid course");
        Box::leak(Box::new(course))
    }

    #[test]
    fn drop_targets_and_hover_cursor_follow_prevent_base_clicks() {
        let mut player = Player::new(quiz()).expect("player");
        player.handle(&Input::Start);
        let items = crate::compose::compose(&player);
        let drag = items
            .iter()
            .find(|it| matches!(&it.hit, Hit::DragItem(_)))
            .expect("a drag item is composed");
        let at = drag.rect.center();
        assert_eq!(open_drop_targets(&player), vec!["box".to_owned()]);
        assert_eq!(
            hover_cursor_icon(&player, &items, &[], at),
            Some(egui::CursorIcon::Grab)
        );

        player.handle(&Input::Click {
            object: "open".into(),
        });
        assert!(player.base_clicks_prevented());
        let items = crate::compose::compose(&player);
        assert!(open_drop_targets(&player).is_empty());
        assert_eq!(hover_cursor_icon(&player, &items, &[], at), None);

        player.handle(&Input::Click {
            object: "close".into(),
        });
        assert!(!player.base_clicks_prevented());
        let items = crate::compose::compose(&player);
        assert_eq!(open_drop_targets(&player), vec!["box".to_owned()]);
        assert_eq!(
            hover_cursor_icon(&player, &items, &[], at),
            Some(egui::CursorIcon::Grab)
        );
    }

    #[test]
    fn a_drag_does_not_start_while_base_clicks_are_prevented() {
        let mut player = Player::new(quiz()).expect("player");
        player.handle(&Input::Start);
        let items = crate::compose::compose(&player);
        let t = SlideTransform::fit(
            Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 720.0)),
            player.course().slide_size,
        )
        .expect("transform");
        let rect_of = |hit: Hit| items.iter().find(|it| it.hit == hit).expect("item").rect;
        let from = t
            .to_screen_rect(rect_of(Hit::DragItem("card".into())))
            .center();
        let to = t
            .to_screen_rect(rect_of(Hit::Object("box".into())))
            .center();
        let events = |from: Pos2, to: Pos2| {
            let press = |pos, pressed| Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            };
            vec![press(from, true), Event::PointerMoved(to), press(to, false)]
        };
        let mut allowed = PointerState {
            drop_targets: vec!["box".into()],
            ..PointerState::default()
        };
        let out = allowed.handle_events(&events(from, to), &t, &items, &|_| false);
        assert!(
            matches!(
                out.as_slice(),
                [Input::DragOver { .. }, Input::DragDropped { .. }]
            ),
            "{out:?}"
        );

        let mut blocked = PointerState {
            drop_targets: vec!["box".into()],
            base_clicks_prevented: true,
            ..PointerState::default()
        };
        let out = blocked.handle_events(&events(from, to), &t, &items, &|_| false);
        assert!(blocked.drag.is_none());
        assert!(
            !out.iter().any(|i| matches!(i, Input::DragDropped { .. })),
            "{out:?}"
        );
    }
}
