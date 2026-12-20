//! Touch-swipe detection for the player (web and native).
//!
//! A swipe is a quick, mostly horizontal touch drag on the slide itself:
//! left goes to the next slide, right to the previous. Detection lives here
//! in the player app; the decision whether the swipe may move lives in
//! `coursecraft-logic`, which receives [`coursecraft_logic::Input::SwipeNext`]
//! or [`coursecraft_logic::Input::SwipePrevious`] and applies exactly the
//! gates the Next/Previous buttons face. Mouse and trackpad drags are not
//! swipes: only egui touch events feed the tracker.

use coursecraft_render::{DrawItem, Hit, Visual, hit_test};
use egui::{Event, Pos2, TouchId, TouchPhase};

/// The shortest touch travel, in screen pixels (points), that counts as a
/// swipe. Shorter touches are taps, presses on controls, or the start of a
/// scroll, so they never navigate.
pub const SWIPE_MIN_DISTANCE_PX: f32 = 50.0;

/// The longest touch duration, in seconds, that counts as a swipe. A slower
/// drag is a deliberate drag (of a panel, a slider, an object), not a flick
/// to the next slide.
pub const SWIPE_MAX_DURATION_SECS: f64 = 0.5;

/// How vertical a swipe may be, as a fraction of its horizontal travel:
/// `|dy| <= SWIPE_MAX_VERTICAL_FRACTION * |dx|`. At 0.5 the gesture points
/// within about 27 degrees of horizontal; anything steeper is a scroll or a
/// vertical drag, not a slide swipe.
pub const SWIPE_MAX_VERTICAL_FRACTION: f32 = 0.5;

/// Which way a classified swipe navigates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwipeDirection {
    /// Swipe left: to the next slide, like the Next button.
    Next,
    /// Swipe right: to the previous slide, like the Previous button.
    Previous,
}

/// Classify one completed touch gesture. Pure: the same numbers always give
/// the same answer, on every platform.
///
/// `is_touch` must be false for mouse and trackpad drags (they are never
/// swipes, however fast or horizontal), and `starts_on_interactive` true
/// when the touch began on a control that owns the gesture (see
/// [`starts_on_interactive`]).
#[must_use]
pub fn classify_swipe(
    start: Pos2,
    end: Pos2,
    duration_secs: f64,
    is_touch: bool,
    starts_on_interactive: bool,
) -> Option<SwipeDirection> {
    if !is_touch || starts_on_interactive {
        return None;
    }
    if !start.x.is_finite()
        || !start.y.is_finite()
        || !end.x.is_finite()
        || !end.y.is_finite()
        || !duration_secs.is_finite()
    {
        return None;
    }
    if duration_secs <= 0.0 || duration_secs > SWIPE_MAX_DURATION_SECS {
        return None;
    }
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    // Finite endpoints can still overflow to an infinite travel (for
    // example `-f32::MAX` to `f32::MAX`); that is not a readable gesture.
    if !dx.is_finite() || !dy.is_finite() {
        return None;
    }
    if dx.abs() < SWIPE_MIN_DISTANCE_PX {
        return None;
    }
    if dy.abs() > dx.abs() * SWIPE_MAX_VERTICAL_FRACTION {
        return None;
    }
    Some(if dx < 0.0 {
        SwipeDirection::Next
    } else {
        SwipeDirection::Previous
    })
}

/// Whether a touch beginning at `slide_pos` (slide coordinates) lands on
/// something that owns the gesture, so it must never become a swipe:
///
/// - a question control (choice, sequence move, hotspot image, drag item,
///   word bank chip or blank, fill-in or matching chrome) or a text link;
/// - a draggable object;
/// - an input widget (slider, dial, text entry, checkbox, radio group,
///   fill-in), a web object, or anything inside a scrolling panel.
///
/// An ordinary object (a picture, a button, plain text) does not block a
/// swipe: a tap on it still clicks, because a swipe travels far past the
/// tap-and-release on the same item.
#[must_use]
pub fn starts_on_interactive(
    items: &[DrawItem],
    slide_pos: Pos2,
    is_draggable_object: &dyn Fn(&str) -> bool,
) -> bool {
    if !slide_pos.x.is_finite() || !slide_pos.y.is_finite() {
        return true;
    }
    // A scrolling panel owns every touch inside its frame (the same test the
    // slide view's panel drag uses), even when a child draws on top of it.
    let in_scroll_panel = items.iter().rev().any(|item| {
        !item.is_state_extra
            && item.opacity > 0.0
            && matches!(item.hit, Hit::Object(_))
            && matches!(item.visual, Visual::ScrollPanel { .. })
            && item.rect.contains(slide_pos)
    });
    if in_scroll_panel {
        return true;
    }
    match hit_test(items, slide_pos) {
        Some(
            Hit::DragItem(_)
            | Hit::Choice(_)
            | Hit::SequenceMove { .. }
            | Hit::HotspotImage
            | Hit::QuestionChrome(_)
            | Hit::WordBankBlank(_)
            | Hit::WordBankWord(_)
            | Hit::TextLink { .. },
        ) => true,
        Some(Hit::Object(id)) => {
            is_draggable_object(&id)
                || items.iter().rev().any(|item| {
                    !item.is_state_extra
                        && item.hit == Hit::Object(id.clone())
                        && matches!(
                            item.visual,
                            Visual::Slider { .. }
                                | Visual::Dial { .. }
                                | Visual::TextEntry { .. }
                                | Visual::Checkbox { .. }
                                | Visual::RadioGroup { .. }
                                | Visual::ScrollPanel { .. }
                                | Visual::Web { .. }
                                | Visual::FillIn { .. }
                        )
                })
        }
        // Exhaustive on purpose: a new Hit variant must compile-fail here
        // rather than silently let a swipe start on a control that owns it.
        Some(Hit::None) | None => false,
    }
}

/// One touch being tracked from press to release.
#[derive(Debug, Clone, Copy)]
struct ActiveTouch {
    id: TouchId,
    start: Pos2,
    started_at: f64,
    /// The start was blocked (interactive object, or outside the slide), so
    /// the release can never classify as a swipe.
    blocked: bool,
}

/// Tracks the first touch in progress and classifies it on release. A second
/// finger never hijacks the gesture, and a cancelled touch is dropped.
#[derive(Debug, Clone, Default)]
pub struct SwipeTracker {
    active: Option<ActiveTouch>,
}

impl SwipeTracker {
    /// A tracker with no touch in progress.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Forget any touch in progress, so its release can never classify as a
    /// swipe. The player calls this when the slide changes under a finger
    /// that is still down.
    pub fn reset(&mut self) {
        self.active = None;
    }

    /// Feed one egui event. `now` is `InputState::time` in seconds and
    /// `touch_blocked` says whether a touch starting at a position is
    /// blocked; it is consulted only for the first touch of a gesture.
    /// Returns the direction when a touch ends as a swipe.
    pub fn handle_event(
        &mut self,
        event: &Event,
        now: f64,
        touch_blocked: &dyn Fn(Pos2) -> bool,
    ) -> Option<SwipeDirection> {
        if matches!(event, Event::WindowFocused(false)) {
            // Losing the window can swallow the touch's End/Cancel; forget
            // it rather than wedging every later touch behind its old id.
            self.active = None;
            return None;
        }
        let Event::Touch { id, phase, pos, .. } = event else {
            // Mouse, trackpad and pen pointer events are not swipes.
            return None;
        };
        match phase {
            TouchPhase::Start => {
                // A fresh touch replaces a stale tracked one (the same id
                // restarted, a non-finite or backwards clock, or a touch
                // held past the swipe window whose End never arrived), so
                // an abandoned touch cannot wedge the tracker forever.
                // A genuine second finger during a live gesture instead
                // blocks the first finger: a pinch-zoom is never a swipe.
                let stale = self.active.as_ref().is_some_and(|active| {
                    let age = now - active.started_at;
                    active.id == *id
                        || !age.is_finite()
                        || age < 0.0
                        || age > SWIPE_MAX_DURATION_SECS
                });
                if stale {
                    self.active = Some(ActiveTouch {
                        id: *id,
                        start: *pos,
                        started_at: now,
                        blocked: touch_blocked(*pos),
                    });
                } else if let Some(active) = self.active.as_mut() {
                    active.blocked = true;
                } else {
                    self.active = Some(ActiveTouch {
                        id: *id,
                        start: *pos,
                        started_at: now,
                        blocked: touch_blocked(*pos),
                    });
                }
                None
            }
            TouchPhase::Move => None,
            TouchPhase::End => {
                let active = self.active.take()?;
                if active.id != *id {
                    // A different finger lifted; the tracked touch is paired
                    // off by id, so put it back.
                    self.active = Some(active);
                    return None;
                }
                classify_swipe(
                    active.start,
                    *pos,
                    now - active.started_at,
                    true,
                    active.blocked,
                )
            }
            TouchPhase::Cancel => {
                if self.active.is_some_and(|active| active.id == *id) {
                    self.active = None;
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use coursecraft_render::{AnimLook, Hit, Visual};
    use egui::{Event, PointerButton, Rect, TouchDeviceId, TouchId, TouchPhase, pos2};

    use super::*;

    fn swipe(start: Pos2, end: Pos2, secs: f64) -> Option<SwipeDirection> {
        classify_swipe(start, end, secs, true, false)
    }

    #[test]
    fn left_is_next_right_is_previous() {
        assert_eq!(
            swipe(pos2(300.0, 200.0), pos2(100.0, 210.0), 0.2),
            Some(SwipeDirection::Next)
        );
        assert_eq!(
            swipe(pos2(100.0, 200.0), pos2(300.0, 190.0), 0.2),
            Some(SwipeDirection::Previous)
        );
    }

    #[test]
    fn distance_and_duration_thresholds_are_inclusive() {
        // Exactly at the limits counts; just past them does not.
        assert_eq!(
            swipe(pos2(100.0, 0.0), pos2(50.0, 0.0), 0.5),
            Some(SwipeDirection::Next)
        );
        assert_eq!(swipe(pos2(100.0, 0.0), pos2(51.0, 0.0), 0.2), None);
        assert_eq!(swipe(pos2(300.0, 0.0), pos2(100.0, 0.0), 0.51), None);
        assert_eq!(swipe(pos2(300.0, 0.0), pos2(100.0, 0.0), 0.0), None);
        assert_eq!(swipe(pos2(300.0, 0.0), pos2(100.0, 0.0), -0.1), None);
    }

    #[test]
    fn mostly_vertical_and_diagonal_travel_is_not_a_swipe() {
        assert_eq!(swipe(pos2(100.0, 100.0), pos2(160.0, 220.0), 0.2), None);
        // dy at exactly half of dx still counts as horizontal.
        assert_eq!(
            swipe(pos2(100.0, 100.0), pos2(200.0, 150.0), 0.2),
            Some(SwipeDirection::Previous)
        );
        assert_eq!(swipe(pos2(100.0, 100.0), pos2(200.0, 151.0), 0.2), None);
    }

    #[test]
    fn pointer_drags_and_interactive_starts_are_never_swipes() {
        let gesture = classify_swipe(pos2(300.0, 100.0), pos2(100.0, 100.0), 0.1, false, false);
        assert_eq!(gesture, None, "a mouse or trackpad drag is not a swipe");
        let gesture = classify_swipe(pos2(300.0, 100.0), pos2(100.0, 100.0), 0.1, true, true);
        assert_eq!(gesture, None, "starting on an interactive object blocks it");
    }

    #[test]
    fn non_finite_gestures_are_not_swipes() {
        // Finite endpoints whose travel overflows to infinity are not swipes.
        assert_eq!(
            swipe(pos2(-f32::MAX, 0.0), pos2(f32::MAX, 0.0), 0.2),
            None,
            "horizontal travel overflowing to +inf"
        );
        assert_eq!(
            swipe(pos2(0.0, -f32::MAX), pos2(100.0, f32::MAX), 0.2),
            None,
            "vertical travel overflowing to +inf"
        );
        assert_eq!(swipe(pos2(f32::NAN, 0.0), pos2(0.0, 0.0), 0.2), None);
        assert_eq!(
            swipe(pos2(300.0, 0.0), pos2(100.0, 0.0), f64::INFINITY),
            None
        );
        assert_eq!(swipe(pos2(300.0, 0.0), pos2(100.0, 0.0), f64::NAN), None);
    }

    fn touch(id: u64, phase: TouchPhase, x: f32, y: f32) -> Event {
        Event::Touch {
            device_id: TouchDeviceId(0),
            id: TouchId(id),
            phase,
            pos: pos2(x, y),
            force: None,
        }
    }

    #[test]
    fn tracker_classifies_a_touch_on_release() {
        let mut tracker = SwipeTracker::new();
        let never_blocked = |_: Pos2| false;
        assert_eq!(
            tracker.handle_event(
                &touch(1, TouchPhase::Start, 300.0, 100.0),
                1.0,
                &never_blocked
            ),
            None
        );
        assert_eq!(
            tracker.handle_event(
                &touch(1, TouchPhase::Move, 220.0, 105.0),
                1.1,
                &never_blocked
            ),
            None
        );
        assert_eq!(
            tracker.handle_event(
                &touch(1, TouchPhase::End, 120.0, 110.0),
                1.2,
                &never_blocked
            ),
            Some(SwipeDirection::Next)
        );
    }

    #[test]
    fn tracker_ignores_pointer_events_second_fingers_and_cancels() {
        let mut tracker = SwipeTracker::new();
        let never_blocked = |_: Pos2| false;
        // A fast mouse drag never even starts a gesture.
        let press = Event::PointerButton {
            pos: pos2(300.0, 100.0),
            button: PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        };
        assert_eq!(tracker.handle_event(&press, 0.0, &never_blocked), None);
        // First finger starts; a second finger's whole gesture is ignored.
        tracker.handle_event(
            &touch(1, TouchPhase::Start, 300.0, 100.0),
            0.0,
            &never_blocked,
        );
        tracker.handle_event(&touch(2, TouchPhase::Start, 0.0, 0.0), 0.05, &never_blocked);
        assert_eq!(
            tracker.handle_event(&touch(2, TouchPhase::End, -300.0, 0.0), 0.1, &never_blocked),
            None
        );
        // Cancelling the tracked finger drops the gesture.
        assert_eq!(
            tracker.handle_event(
                &touch(1, TouchPhase::Cancel, 200.0, 100.0),
                0.15,
                &never_blocked
            ),
            None
        );
        assert_eq!(
            tracker.handle_event(&touch(1, TouchPhase::End, 0.0, 100.0), 0.2, &never_blocked),
            None
        );
    }

    #[test]
    fn losing_window_focus_clears_an_active_touch() {
        let mut tracker = SwipeTracker::new();
        let never_blocked = |_: Pos2| false;
        tracker.handle_event(
            &touch(1, TouchPhase::Start, 300.0, 100.0),
            1.0,
            &never_blocked,
        );
        assert_eq!(
            tracker.handle_event(&Event::WindowFocused(false), 1.1, &never_blocked),
            None
        );
        // The abandoned finger's late release classifies nothing, and a new
        // touch afterwards swipes normally (the tracker is not wedged).
        assert_eq!(
            tracker.handle_event(
                &touch(1, TouchPhase::End, 100.0, 100.0),
                1.2,
                &never_blocked
            ),
            None
        );
        tracker.handle_event(
            &touch(2, TouchPhase::Start, 300.0, 100.0),
            2.0,
            &never_blocked,
        );
        assert_eq!(
            tracker.handle_event(
                &touch(2, TouchPhase::End, 100.0, 100.0),
                2.2,
                &never_blocked
            ),
            Some(SwipeDirection::Next)
        );
    }

    #[test]
    fn an_abandoned_touch_does_not_wedge_the_next_touch() {
        let mut tracker = SwipeTracker::new();
        let never_blocked = |_: Pos2| false;
        // Finger 1 starts and its End/Cancel never arrives.
        tracker.handle_event(
            &touch(1, TouchPhase::Start, 300.0, 100.0),
            0.0,
            &never_blocked,
        );
        // Past the swipe window a new touch replaces the stale one.
        tracker.handle_event(
            &touch(2, TouchPhase::Start, 300.0, 100.0),
            1.0,
            &never_blocked,
        );
        assert_eq!(
            tracker.handle_event(
                &touch(2, TouchPhase::End, 100.0, 100.0),
                1.2,
                &never_blocked
            ),
            Some(SwipeDirection::Next),
            "the fresh touch, not the abandoned one, is tracked"
        );
    }

    #[test]
    fn a_second_finger_blocks_the_first_fingers_release() {
        let mut tracker = SwipeTracker::new();
        let never_blocked = |_: Pos2| false;
        tracker.handle_event(
            &touch(1, TouchPhase::Start, 300.0, 100.0),
            0.0,
            &never_blocked,
        );
        // A pinch-zoom's second finger lands while the first is live.
        tracker.handle_event(
            &touch(2, TouchPhase::Start, 280.0, 100.0),
            0.05,
            &never_blocked,
        );
        assert_eq!(
            tracker.handle_event(
                &touch(1, TouchPhase::End, 100.0, 100.0),
                0.1,
                &never_blocked
            ),
            None,
            "two-finger gestures never classify as a swipe"
        );
    }

    #[test]
    fn reset_forgets_the_active_touch() {
        let mut tracker = SwipeTracker::new();
        let never_blocked = |_: Pos2| false;
        tracker.handle_event(
            &touch(1, TouchPhase::Start, 300.0, 100.0),
            0.0,
            &never_blocked,
        );
        tracker.reset();
        assert_eq!(
            tracker.handle_event(
                &touch(1, TouchPhase::End, 100.0, 100.0),
                0.1,
                &never_blocked
            ),
            None
        );
    }

    #[test]
    fn tracker_honours_a_blocked_start() {
        let mut tracker = SwipeTracker::new();
        let blocked = |_: Pos2| true;
        tracker.handle_event(&touch(7, TouchPhase::Start, 300.0, 100.0), 2.0, &blocked);
        assert_eq!(
            tracker.handle_event(&touch(7, TouchPhase::End, 100.0, 100.0), 2.1, &blocked),
            None
        );
    }

    fn item(hit: Hit, visual: Visual) -> DrawItem {
        DrawItem {
            hit,
            rect: Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 100.0)),
            visual,
            dimmed: false,
            opacity: 1.0,
            clip: None,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
            shadow: None,
            glow: None,
            media_time_ms: None,
            links: Vec::new(),
            show_table_overflow: false,
            clip_rect: None,
            mark: None,
            is_state_extra: false,
            anim: AnimLook::IDENTITY,
            group_anim: None,
            stretch: false,
        }
    }

    fn plain_visual() -> Visual {
        Visual::ImagePlaceholder {
            label: "x".to_owned(),
        }
    }

    #[test]
    fn interactive_starts_block_and_plain_objects_do_not() {
        let centre = pos2(50.0, 50.0);
        let not_draggable = |_: &str| false;
        let plain = [item(Hit::Object("pic".into()), plain_visual())];
        assert!(!starts_on_interactive(&plain, centre, &not_draggable));

        let slider = [item(
            Hit::Object("vol".into()),
            Visual::Slider {
                value: 0.5,
                min: 0.0,
                max: 1.0,
                step: 0.0,
                orientation: coursecraft_course::Orientation::Horizontal,
                handle_size: coursecraft_course::DEFAULT_SLIDER_HANDLE_SIZE,
            },
        )];
        assert!(starts_on_interactive(&slider, centre, &not_draggable));

        let entry = [item(
            Hit::Object("name".into()),
            Visual::TextEntry {
                text: String::new(),
                placeholder: String::new(),
                multiline: false,
            },
        )];
        assert!(starts_on_interactive(&entry, centre, &not_draggable));

        let web = [item(
            Hit::Object("page".into()),
            Visual::Web {
                label: "site".to_owned(),
            },
        )];
        assert!(starts_on_interactive(&web, centre, &not_draggable));

        let drag_item = [item(Hit::DragItem("card".into()), plain_visual())];
        assert!(starts_on_interactive(&drag_item, centre, &not_draggable));

        let choice = [item(Hit::Choice("a".into()), plain_visual())];
        assert!(starts_on_interactive(&choice, centre, &not_draggable));

        let word_bank_word = [item(Hit::WordBankWord(0), plain_visual())];
        assert!(
            starts_on_interactive(&word_bank_word, centre, &not_draggable),
            "dragging a word bank chip owns the gesture"
        );
        let word_bank_blank = [item(Hit::WordBankBlank(0), plain_visual())];
        assert!(
            starts_on_interactive(&word_bank_blank, centre, &not_draggable),
            "a word bank blank owns the gesture"
        );

        let button = [item(Hit::Object("btn".into()), plain_visual())];
        assert!(
            starts_on_interactive(&button, centre, &|id| id == "btn"),
            "a draggable object owns the gesture"
        );
        assert!(!starts_on_interactive(&button, centre, &not_draggable));
    }

    #[test]
    fn m97_t2_enlarged_slider_handle_blocks_a_swipe() {
        let not_draggable = |_: &str| false;
        let mut slider = item(
            Hit::Object("vol".into()),
            Visual::Slider {
                value: 50.0,
                min: 0.0,
                max: 100.0,
                step: 1.0,
                orientation: coursecraft_course::Orientation::Horizontal,
                handle_size: 64.0,
            },
        );
        slider.rect = Rect::from_min_size(pos2(100.0, 100.0), egui::vec2(200.0, 24.0));
        let items = [slider];
        assert!(starts_on_interactive(
            &items,
            pos2(200.0, 101.0),
            &not_draggable
        ));
        assert!(!starts_on_interactive(
            &items,
            pos2(200.0, 92.0),
            &not_draggable
        ));
    }

    #[test]
    fn a_touch_inside_a_scroll_panel_is_blocked() {
        let centre = pos2(50.0, 50.0);
        let not_draggable = |_: &str| false;
        let items = [
            item(
                Hit::Object("panel".into()),
                Visual::ScrollPanel {
                    content_height: 400.0,
                    bar: coursecraft_course::ScrollBar::Visible,
                    offset: 0.0,
                    authoring: false,
                    thumb: None,
                },
            ),
            item(Hit::Object("child".into()), plain_visual()),
        ];
        assert!(
            starts_on_interactive(&items, centre, &not_draggable),
            "even with a plain child on top, the panel owns the touch"
        );
        assert!(!starts_on_interactive(
            &items,
            pos2(500.0, 500.0),
            &not_draggable
        ));

        // A scroll panel visual whose hit is not its own object (the panel
        // is disabled beneath a layer that prevents base clicks) does not
        // own the touch: only a live panel object swallows the swipe.
        let disabled_panel = [
            item(
                Hit::None,
                Visual::ScrollPanel {
                    content_height: 400.0,
                    bar: coursecraft_course::ScrollBar::Visible,
                    offset: 0.0,
                    authoring: false,
                    thumb: None,
                },
            ),
            item(Hit::Object("child".into()), plain_visual()),
        ];
        assert!(
            !starts_on_interactive(&disabled_panel, centre, &not_draggable),
            "a panel that is not a live object does not block the swipe"
        );
    }
}
