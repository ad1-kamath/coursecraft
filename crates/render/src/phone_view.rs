//! Scrolling the column of a phone, and keeping it from frame to frame. What stands where is
//! in [`crate::phone`]. Nothing of this is saved: it is about how the learner looks at the
//! slide, not about the course.

use std::sync::Arc;

use coursecraft_course::{
    Course, Layer, PhoneMetrics, Size, Slide, phone_column_wanted, phone_fallback,
};
use coursecraft_logic::Player;
use egui::{Event, Key, Modifiers, Pos2, Rect, TouchPhase, Ui, vec2};

use crate::compose::{DrawItem, Hit, Visual, item_hit_test};
use crate::layout::SlideTransform;
use crate::phone::{PhoneScroll, PhoneStage};
use crate::phone_order::Plans;

/// How far a finger moves before the gesture is a scroll or a swipe and no longer a press.
const TOUCH_SLOP: f32 = 8.0;
/// A movement that goes up or down by less than this share of its way sideways is level, as
/// for the swipe to another slide.
const LEVEL: f32 = 0.5;
/// How much farther a level movement goes before it is surely a swipe.
const SURELY_LEVEL: f32 = 6.0;
/// A step of an arrow key, in points.
const ARROW_STEP: f32 = 40.0;
/// How much of the window Page Up and Page Down move.
const PAGE: f32 = 0.9;
/// Far enough for Home and End.
const FAR: f32 = 1.0e9;

/// The player frame's word that the slide shows as a column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhoneWindow {
    /// The size of one point of the player's layout on the screen. A preview may shrink it.
    pub point: f32,
    /// Whether the keyboard may scroll: nothing modal is open over the slide.
    pub keys: bool,
    /// Whether the arrow keys may scroll too: no control has the focus.
    pub arrows: bool,
}

/// A finger on the column.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Finger {
    id: u64,
    start: Pos2,
    last: Pos2,
    scrolling: bool,
}

/// The column between frames.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PhoneColumn {
    window: Option<PhoneWindow>,
    stage: Option<Arc<PhoneStage>>,
    plans: Plans,
    scroll: PhoneScroll,
    /// The slide entry this belongs to. Every entry starts at the top.
    entry: Option<u64>,
    finger: Option<Finger>,
    /// The answers given and the layers open in the last frame.
    attempts: u32,
    layers: Vec<String>,
    /// Where the slide's own column stood when a layer took its place.
    under: Option<f32>,
}

impl PhoneColumn {
    pub(crate) fn set_window(&mut self, window: Option<PhoneWindow>) {
        self.window = window;
    }

    pub(crate) const fn stage(&self) -> Option<&Arc<PhoneStage>> {
        self.stage.as_ref()
    }

    /// Bring `rect`, a place in the window as last drawn, into view.
    pub(crate) fn reveal(&mut self, rect: Rect, object: Option<&str>) {
        if let Some(stage) = &self.stage {
            self.scroll = stage.showing(rect, object);
        }
    }

    /// Scroll by this frame's wheel, touches and keys. Returns whether a finger is scrolling,
    /// in which case the pointer events of this frame are no press on the slide.
    pub(crate) fn read_input(
        &mut self,
        ui: &Ui,
        events: &[Event],
        transform: Option<&SlideTransform>,
        items: &[DrawItem],
        blocked: &dyn Fn(Pos2) -> bool,
        draggable: &dyn Fn(&str) -> bool,
    ) -> bool {
        let (Some(window), Some(stage), Some(t)) = (self.window, &self.stage, transform) else {
            self.finger = None;
            return false;
        };
        let scale = t.scale().max(1.0e-6);
        let free = |pos: Pos2| t.slide_rect().contains(pos) && !blocked(pos);
        let mut by = 0.0;
        let mut taken = false;
        for event in events {
            match event {
                Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } if !modifiers.ctrl && !modifiers.command => {
                    let at = ui.input(|i| i.pointer.hover_pos());
                    let Some(pos) = at.filter(|pos| free(*pos)) else {
                        continue;
                    };
                    if crate::view::panel_under(items, t.to_slide_pos(pos)) {
                        continue;
                    }
                    let unit = match unit {
                        egui::MouseWheelUnit::Point => 1.0,
                        egui::MouseWheelUnit::Line => 30.0,
                        egui::MouseWheelUnit::Page => t.slide_rect().height() * PAGE,
                    };
                    by -= delta.y * unit / scale;
                }
                Event::Touch { id, phase, pos, .. } => {
                    let start_free =
                        || free(*pos) && !holds_gesture(items, t.to_slide_pos(*pos), draggable);
                    by += follow(
                        &mut self.finger,
                        (id.0, *phase, *pos),
                        TOUCH_SLOP * window.point,
                        &start_free,
                        &mut taken,
                    ) / scale;
                }
                _ => {}
            }
        }
        if window.keys && !ui.ctx().text_edit_focused() {
            let page = stage.size().h as f32 * PAGE;
            by += scroll_keys(ui, page, ARROW_STEP * window.point / scale, window.arrows);
        }
        if by.is_finite() && by != 0.0 {
            self.scroll = stage.scrolled(by);
            ui.ctx().request_repaint();
        }
        taken
    }

    /// Lay the slide out in `rect` of the screen. `None` when it shows whole.
    pub(crate) fn lay_out(
        &mut self,
        ctx: &egui::Context,
        player: &Player<'_>,
        rect: Rect,
    ) -> Option<SlideTransform> {
        let window = self
            .window
            .filter(|window| window.point.is_finite() && window.point > 0.0);
        let (Some(window), false) = (window, player.lightbox_open()) else {
            self.stage = None;
            self.finger = None;
            return None;
        };
        let slide = player.current_slide()?;
        let metrics = PhoneMetrics::new(
            player.course().slide_size.w as f32,
            rect.width() / window.point,
        );
        let scale = window.point / metrics.unit;
        let shown = rect.size() / scale;
        if !shown.is_finite() || shown.x < 1.0 || shown.y < 1.0 {
            self.stage = None;
            return None;
        }
        let size = Size {
            w: shown.x.ceil().min(1.0e6) as u32,
            h: shown.y.ceil().min(1.0e6) as u32,
        };
        let attempts = player
            .state()
            .answers
            .get(&slide.id)
            .map_or(0, |answer| answer.attempts);
        let entry = Some(player.slide_entry_seq());
        let entered = self.entry != entry;
        if entered {
            self.entry = entry;
            self.scroll = PhoneScroll::default();
            self.finger = None;
            self.under = None;
        }
        let open: Vec<&Layer> = slide
            .layers
            .iter()
            .filter(|layer| player.state().visible_layers.contains(&layer.id))
            .collect();
        // A layer that takes the place of the slide starts at its top, and the slide comes back
        // as it was left.
        if open.iter().any(|layer| layer.hide_base_objects) {
            let before = self.scroll.column;
            if open
                .iter()
                .any(|layer| layer.hide_base_objects && !self.layers.contains(&layer.id))
            {
                self.scroll.column = 0.0;
            }
            if self.under.is_none() {
                self.under = Some(before);
            }
        } else if let Some(before) = self.under.take() {
            self.scroll.column = before;
        }
        let plans = &mut self.plans;
        let mut place = |scroll| PhoneStage::lay_out(ctx, player, plans, size, metrics, scroll);
        let mut stage = place(self.scroll)?;
        if stage.sheet() != self.stage.as_deref().and_then(PhoneStage::sheet)
            && self.scroll.sheet > 0.0
        {
            // Another sheet starts at its top.
            stage = place(PhoneScroll {
                sheet: 0.0,
                ..self.scroll
            })?;
        }
        // The answer's feedback comes to the learner, and so does a layer that blocks the
        // slide. No other layer scrolls the column.
        if !entered {
            let answered = attempts > self.attempts;
            let objects = open
                .iter()
                .filter(|layer| {
                    !self.layers.contains(&layer.id) && (answered || layer.prevents_base_clicks())
                })
                .flat_map(|layer| layer.objects.iter())
                .map(|object| object.id.as_str());
            if let Some(scroll) = stage.showing_objects(objects) {
                stage = place(scroll)?;
            }
        }
        self.attempts = attempts;
        self.layers.clone_from(&player.state().visible_layers);
        self.scroll = stage.scroll();
        self.stage = Some(Arc::new(stage));
        Some(SlideTransform::from_parts(scale, rect, shown))
    }
}

/// Follow one finger. Returns how far the column moves on the screen.
fn follow(
    finger: &mut Option<Finger>,
    (id, phase, pos): (u64, TouchPhase, Pos2),
    slop: f32,
    start_free: &dyn Fn() -> bool,
    taken: &mut bool,
) -> f32 {
    match phase {
        TouchPhase::Start => {
            // A second finger is not a scroll.
            *finger = (finger.is_none() && start_free()).then_some(Finger {
                id,
                start: pos,
                last: pos,
                scrolling: false,
            });
            0.0
        }
        TouchPhase::Move => {
            let Some(held) = finger.as_mut().filter(|held| held.id == id) else {
                return 0.0;
            };
            let moved = pos - held.start;
            if !held.scrolling && moved.length() > slop {
                if moved.y.abs() > moved.x.abs() * LEVEL {
                    held.scrolling = true;
                } else if moved.length() > slop * SURELY_LEVEL {
                    // A swipe to the next or the previous slide.
                    *finger = None;
                    return 0.0;
                }
            }
            if !held.scrolling {
                return 0.0;
            }
            *taken = true;
            let by = held.last.y - pos.y;
            held.last = pos;
            by
        }
        TouchPhase::End | TouchPhase::Cancel => {
            if finger.is_some_and(|held| held.id == id) {
                *taken |= finger.is_some_and(|held| held.scrolling);
                *finger = None;
            }
            0.0
        }
    }
}

/// Whether what is at `pos` uses a finger that moves: something to drag, a slider, a dial or a
/// panel with its own scrolling.
fn holds_gesture(items: &[DrawItem], pos: Pos2, draggable: &dyn Fn(&str) -> bool) -> bool {
    if crate::view::panel_under(items, pos) {
        return true;
    }
    let Some(top) = items
        .iter()
        .rev()
        .find(|item| item.hit != Hit::None && item.opacity > 0.0 && item_hit_test(item, pos))
    else {
        return false;
    };
    match &top.hit {
        Hit::DragItem(_) | Hit::WordBankWord(_) | Hit::WordBankBlank(_) => true,
        Hit::Object(id) => {
            draggable(id)
                || items.iter().any(|item| {
                    item.hit == top.hit
                        && matches!(item.visual, Visual::Slider { .. } | Visual::Dial { .. })
                })
        }
        _ => false,
    }
}

/// How far the keys pressed this frame scroll, in slide units.
fn scroll_keys(ui: &Ui, page: f32, step: f32, arrows: bool) -> f32 {
    ui.input_mut(|i| {
        let mut by = 0.0;
        for (key, each) in [
            (Key::PageUp, -page),
            (Key::PageDown, page),
            (Key::Home, -FAR),
            (Key::End, FAR),
            (Key::ArrowUp, -step),
            (Key::ArrowDown, step),
        ] {
            if arrows || !matches!(key, Key::ArrowUp | Key::ArrowDown) {
                by += each * i.count_and_consume_key(Modifiers::NONE, key) as f32;
            }
        }
        by
    })
}

/// Whether `event` is one a scrolling finger also sends as a pointer.
pub(crate) const fn is_press_event(event: &Event) -> bool {
    matches!(
        event,
        Event::PointerButton { .. } | Event::PointerMoved(_) | Event::Touch { .. }
    )
}

/// The rect of the whole window, for what drags inside it.
pub(crate) fn window_rect(size: Size) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(size.w as f32, size.h as f32))
}

/// The editor's Phone view of one slide at rest: the learner's column when Phone layout
/// is on and the slide does not fall back, else the whole slide as the phone shows it.
#[derive(Debug, Clone)]
pub struct PhoneViewFrame {
    /// What to draw, in the coordinate space of `size`.
    pub items: Vec<DrawItem>,
    /// The column, when the slide shows as one.
    pub stage: Option<PhoneStage>,
    /// The space the frame is drawn in: the column's window, or the whole slide's size.
    pub size: Size,
    /// Where the column is scrolled.
    pub scroll: PhoneScroll,
    /// Whether the slide shows as the learner's phone column.
    pub column: bool,
    /// Whether the slide asks for the phone column (course or slide setting).
    pub wanted: bool,
    /// Why the slide falls back to the whole slide, if it does.
    pub fallback: Option<coursecraft_course::PhoneFallback>,
}

impl PhoneViewFrame {
    /// Whether the block of `object` has a block above and below it in the column.
    #[must_use]
    pub fn block_neighbors(&self, object: &str) -> Option<(bool, bool)> {
        self.stage.as_ref()?.block_neighbors(object)
    }
}

/// Lay out `slide` as Phone view shows it: at the slide's first state, with `layers` open.
/// The column uses the learner's [`PhoneStage`] and [`PHONE_VIEWPORT`](crate::PHONE_VIEWPORT);
/// a slide whose Phone layout is off or that falls back is drawn whole.
#[must_use]
pub fn compose_phone_view(
    ctx: &egui::Context,
    course: &Course,
    slide: &Slide,
    layers: &[String],
    scroll: PhoneScroll,
) -> Option<PhoneViewFrame> {
    let wanted = phone_column_wanted(course, slide);
    let fallback = phone_fallback(course, slide);
    let column = wanted && fallback.is_none();
    let player = Player::at_rest(course, slide, layers);
    if column {
        let (viewport_w, viewport_h) = crate::PHONE_VIEWPORT;
        let metrics = PhoneMetrics::new(course.slide_size.w as f32, viewport_w as f32);
        let shown_w = (viewport_w as f32 * metrics.unit).ceil();
        let shown_h = (viewport_h as f32 * metrics.unit).ceil();
        if !shown_w.is_finite() || !shown_h.is_finite() || shown_w < 1.0 || shown_h < 1.0 {
            return None;
        }
        let size = Size {
            w: shown_w.min(1.0e6) as u32,
            h: shown_h.min(1.0e6) as u32,
        };
        let mut plans = Plans::default();
        let stage = PhoneStage::lay_out(ctx, &player, &mut plans, size, metrics, scroll)?;
        let mut items = crate::compose::compose_at_rest(&player);
        crate::text_layout::fill_item_links(ctx, &mut items);
        stage.reflow(ctx, &mut items);
        crate::fill_marker_card_rects(ctx, &mut items, stage.size());
        let scroll = stage.scroll();
        Some(PhoneViewFrame {
            items,
            stage: Some(stage),
            size,
            scroll,
            column: true,
            wanted,
            fallback,
        })
    } else {
        let size = course.slide_size;
        let mut items = crate::compose::compose_at_rest(&player);
        crate::text_layout::fill_item_links(ctx, &mut items);
        crate::fill_marker_card_rects(ctx, &mut items, size);
        crate::adjust_question_prompt_layout(ctx, &mut items, slide, Some(&course.theme), size);
        Some(PhoneViewFrame {
            items,
            stage: None,
            size,
            scroll: PhoneScroll::default(),
            column: false,
            wanted,
            fallback,
        })
    }
}
