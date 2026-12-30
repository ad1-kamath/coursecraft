//! The navigation rules of one slide: the conditions that lock Next and
//! Previous, going on by itself, and which slides the slide numbers count.

use coursecraft_course::{
    Action, Condition, Event, PlayerButton, PlayerSettings, Slide, SlidePlayerOverrides,
    SlideTarget, Trigger,
};

use super::{Queue, TraceSink, warn};
use crate::{BlockReason, Effect, Input, NextLockedReason, Player};

impl Player<'_> {
    /// Whether `rule` holds on `slide`, by its own settings or by those of the
    /// draw slide it stands in for.
    fn slide_rule(&self, slide: &Slide, rule: fn(&SlidePlayerOverrides) -> bool) -> bool {
        slide.player.as_ref().is_some_and(rule)
            || self
                .drawn
                .get(&slide.id)
                .and_then(|draw| self.course.slides().find(|s| s.id == *draw))
                .and_then(|draw| draw.player.as_ref())
                .is_some_and(rule)
    }

    /// Whether the condition `pick` finds on the current slide holds, or there is none.
    pub(crate) fn lock_is_open(
        &self,
        pick: fn(&SlidePlayerOverrides) -> Option<&Condition>,
    ) -> bool {
        self.current_slide().is_none_or(|slide| {
            slide
                .player
                .as_ref()
                .and_then(pick)
                .is_none_or(|condition| self.eval(condition, 0))
                || self.question_is_closed(slide)
        })
    }

    fn answered_right(&self, slide: &Slide) -> bool {
        self.st.answers.get(&slide.id).is_some_and(|a| a.correct)
    }

    /// Whether `slide` holds a question that time or the attempts of its quiz closed, so an
    /// answer, or the triggers of one given before a new start, will never come. Not one
    /// answered right before its own time ended: its triggers have run.
    pub(crate) fn question_over_on(&self, slide: &Slide) -> bool {
        slide.question.is_some()
            && (self.quiz_time_over_on(slide)
                || self.quiz_attempts_over_on(slide)
                || (self.question_time_over_on(slide) && !self.answered_right(slide)))
    }

    /// Whether `slide` holds a question that takes no more answers and was not answered
    /// right, or that is over whatever was answered (see [`Self::question_over_on`]). A
    /// lock there could wait for good for what only an answer brings, so none holds.
    fn question_is_closed(&self, slide: &Slide) -> bool {
        slide.question.is_some()
            && (self.question_over_on(slide)
                || (self.question_locked_on(slide) && !self.answered_right(slide)))
    }

    /// Turn Previous and Next on in `settings`, those of the current `slide`, when its
    /// question is over and nothing else leads on. See "A way on" in
    /// `docs/spec/triggers.md`.
    pub(crate) fn give_way_on(&self, slide: &Slide, settings: &mut PlayerSettings) {
        if settings.nav_available()
            || self.st.reviewing_from.is_some()
            || self.st.lightbox.is_some()
            || !(self.question_over_on(slide) || self.question_time_over_on(slide))
        {
            return;
        }
        let Some(next) = self.slides.get(self.st.slide.saturating_add(1)) else {
            return;
        };
        if self.goes_on_by_itself()
            || (settings.menu_available() && self.can_go_to(&next.id))
            || self.trigger_leads_on(slide)
        {
            return;
        }
        if !settings.show_bar {
            settings.show_bar = true;
            settings.show_menu = false;
            settings.show_seekbar = false;
        }
        settings.show_nav = true;
    }

    /// Whether the slide's own Submit button is still there for the learner, or on its way.
    /// One that a trigger hid, or whose time on the timeline is over, leaves the work to the
    /// player bar; a disabled one is the author's way to make the learner wait.
    pub(crate) fn own_submit_there(&self, slide: &Slide) -> bool {
        let duration = self.timeline_duration(slide, None);
        let clock = self.timeline_clock(None).ms;
        slide.has_own_submit()
            && slide.own_submit_buttons().any(|button| {
                let end = button.timing.end_ms.unwrap_or(duration);
                let gone =
                    clock >= end && (button.timing.end_ms.is_some() || button.exit.is_some());
                self.object_state(&button.id) != Some("hidden")
                    && !gone
                    && button.timing.start_ms <= duration
            })
    }

    /// Whether a trigger of the slide, or of a layer that shows, can still take the learner
    /// on from here.
    fn trigger_leads_on(&self, slide: &Slide) -> bool {
        let base = (!self.base_clicks_prevented_on(slide))
            .then_some((None, &slide.triggers))
            .into_iter();
        let layers = self
            .st
            .visible_layers
            .iter()
            .filter_map(|id| slide.layer(id))
            .map(|layer| (Some(layer.id.as_str()), &layer.triggers));
        base.chain(layers).any(|(owner, triggers)| {
            triggers.iter().any(|trigger| {
                !trigger.disabled
                    && self.goes_further(&trigger.action)
                    && self.can_still_fire(slide, owner, trigger)
                    && trigger
                        .condition
                        .as_ref()
                        .is_none_or(|condition| self.eval(condition, 0))
            })
        })
    }

    /// Whether `action` goes to a slide after the current one. Leaving the course is no way
    /// on: the rest of it would stay out of reach.
    fn goes_further(&self, action: &Action) -> bool {
        let Action::JumpToSlide { target } = action else {
            return false;
        };
        let id = match target {
            SlideTarget::Next => return true,
            SlideTarget::Previous | SlideTarget::LastVisited => return false,
            SlideTarget::Id(id) => Some(id.as_str()),
            SlideTarget::Scene(scene) => self
                .course
                .scenes
                .iter()
                .find(|s| s.id == *scene)
                .and_then(|s| s.start_slide_id()),
        };
        id.and_then(|id| self.slide_position(id))
            .is_some_and(|position| position > self.st.slide)
    }

    /// Whether the learner can set off `trigger` by a click on what is there or still to
    /// come, or the timeline will.
    fn can_still_fire(&self, slide: &Slide, owner: Option<&str>, trigger: &Trigger) -> bool {
        match &trigger.when {
            Event::Click { object } | Event::DoubleClick { object } => {
                let comes_later = || {
                    let clock = match owner {
                        None => Some(self.st.base.ms),
                        Some(layer) => self.st.layer_clocks.get(layer).map(|clock| clock.ms),
                    };
                    self.object_state(object) != Some("hidden")
                        && slide.object(object).is_some_and(|(object, _)| {
                            clock.is_some_and(|ms| object.timing.start_ms > ms)
                        })
                };
                self.object_state(object) != Some("disabled")
                    && (self.object_is_live(object) || comes_later())
            }
            Event::TimelineEnds { layer: None } => !self.st.base.ended,
            Event::TimelineEnds { layer: Some(layer) } => self
                .st
                .layer_clocks
                .get(layer)
                .is_some_and(|clock| !clock.ended && self.st.visible_layers.contains(layer)),
            _ => false,
        }
    }

    /// The number of `id` as the slide numbers count it, from 1. `None` for a slide
    /// that is not counted or not in play.
    #[must_use]
    pub fn counted_position(&self, id: &str) -> Option<usize> {
        let index = self.slide_position(id)?;
        self.is_counted(index)
            .then(|| (0..=index).filter(|i| self.is_counted(*i)).count())
    }

    /// Whether the Previous button works right now: false while the slide's
    /// `previous_when` condition does not hold. Never locked in an answer review.
    #[must_use]
    pub fn can_previous(&self) -> bool {
        !self.st.started
            || self.st.reviewing_from.is_some()
            || self.lock_is_open(|rules| rules.previous_when.as_ref())
    }

    /// Whether the player goes on by itself when the current slide's timeline ends.
    #[must_use]
    pub fn goes_on_by_itself(&self) -> bool {
        self.current_slide().is_some_and(|slide| {
            slide.duration_ms > 0 && self.slide_rule(slide, |rules| rules.auto_advance)
        })
    }

    /// Whether the slide numbers count the slide at play-order position `index`.
    pub(crate) fn is_counted(&self, index: usize) -> bool {
        self.slides
            .get(index)
            .is_some_and(|slide| !self.slide_rule(slide, |rules| rules.uncounted))
    }

    /// Whether an answer review shows `slide`.
    #[must_use]
    pub fn shown_in_review(&self, slide: &Slide) -> bool {
        !self.slide_rule(slide, |rules| rules.skip_in_review)
    }

    /// The number of the current slide and how many slides are numbered, as the
    /// player bar shows them. `None` on a slide that is not counted.
    #[must_use]
    pub fn slide_number(&self) -> Option<(usize, usize)> {
        let current = self.st.slide;
        self.is_counted(current).then(|| {
            let total = (0..self.slides.len()).filter(|i| self.is_counted(*i));
            let before = (0..current).filter(|i| self.is_counted(*i)).count();
            (before.saturating_add(1), total.count())
        })
    }

    /// Whether something the learner has to finish first keeps the slide.
    fn slide_is_held(&self) -> bool {
        let open_question = self
            .current_slide()
            .is_some_and(|slide| slide.question.is_some() && !self.question_locked_on(slide));
        open_question
            || self.st.player_paused
            || self.st.lightbox.is_some()
            || self.dialog_layer_open()
            || self.base_clicks_prevented()
            || self.feedback_layer_open()
            || self.zoomed_object().is_some()
            || self.video_window_object().is_some()
    }

    /// Go on to the next slide when this one goes on by itself, its timeline has
    /// ended and nothing holds it. Returns whether the player moved.
    pub(super) fn auto_advance(
        &mut self,
        out: &mut Vec<Effect>,
        trace: Option<&mut TraceSink<'_>>,
    ) -> bool {
        if !self.st.started
            || self.st.exited
            || self.st.reviewing_from.is_some()
            || self.st.lightbox.is_some()
            || !self.goes_on_by_itself()
        {
            return false;
        }
        let ended = self.st.base.ended;
        let entry = self.st.slide_entry_seq;
        if self.auto_advance_entry != Some(entry) {
            self.note_auto_advance_entry();
        }
        if !ended {
            self.auto_advance_waits = false;
            return false;
        }
        if self.auto_advance_waits
            || self.st.slide.saturating_add(1) >= self.slides.len()
            || self.slide_is_held()
            || !self.can_next()
        {
            return false;
        }
        let mut q = Queue::new();
        self.jump(&SlideTarget::Next, &mut q, out);
        self.process(&mut q, out, trace);
        true
    }

    /// Look at the slide as the learner finds it. One that has ended already, because
    /// they came back to it, waits for them, unless there is no Next to press.
    pub(super) fn note_auto_advance_entry(&mut self) {
        self.auto_advance_entry = Some(self.st.slide_entry_seq);
        self.auto_advance_waits = self.st.base.ended && self.effective_player().nav_available();
    }

    /// A Next or Previous input, by the button or a swipe. Returns whether the
    /// player jumped; the events of the new slide are left in `q`.
    ///
    /// A swipe is the same input as the button it stands in for, plus its own
    /// on/off switch: every other gate is the button's.
    pub(super) fn nav_input(
        &mut self,
        input: &Input,
        q: &mut Queue,
        out: &mut Vec<Effect>,
        mut trace: Option<&mut TraceSink<'_>>,
    ) -> bool {
        let forward = matches!(input, Input::Next | Input::SwipeNext);
        if let Some((reason, text)) = self.nav_refusal(input, forward) {
            if let Some(reason) = reason {
                self.trace_block(&mut trace, None, reason);
            }
            warn(out, text);
            return false;
        }
        if self.st.reviewing_from.is_some() {
            self.review_nav(forward, q, out);
            self.process(q, out, trace);
            return false;
        }
        let (button, target) = if forward {
            (PlayerButton::Next, SlideTarget::Next)
        } else {
            (PlayerButton::Previous, SlideTarget::Previous)
        };
        if !self.press_player_button(button, q, out, trace) {
            return false;
        }
        self.jump(&target, q, out);
        true
    }

    /// Why a Next or Previous input does nothing now, with the warning it gives.
    fn nav_refusal(
        &self,
        input: &Input,
        forward: bool,
    ) -> Option<(Option<BlockReason>, &'static str)> {
        if self.dialog_layer_open() {
            return Some((
                None,
                "player navigation is disabled while a dialog layer is open",
            ));
        }
        if self.st.lightbox.is_some() {
            return Some((
                Some(BlockReason::LightboxBlocksNav),
                "player navigation is disabled while a lightbox is open",
            ));
        }
        let settings = self.effective_player();
        let swipe_off = match input {
            Input::SwipeNext => !settings.swipe_next,
            Input::SwipePrevious => !settings.swipe_prev,
            _ => false,
        };
        if swipe_off {
            return Some((
                Some(BlockReason::SwipeDisabled),
                "swipe navigation is turned off on this slide",
            ));
        }
        if self.st.reviewing_from.is_some() {
            return None;
        }
        if !settings.nav_available() {
            return Some((
                Some(BlockReason::NavDisabled),
                "player navigation is turned off on this slide",
            ));
        }
        if forward && let Some(reason) = self.next_locked_reason() {
            return Some((
                Some(BlockReason::NextLocked),
                match reason {
                    NextLockedReason::VideosWatched => {
                        "Next is locked until all videos on this slide are watched"
                    }
                    NextLockedReason::TimelineEnds
                    | NextLockedReason::Variable
                    | NextLockedReason::Condition => "Next is locked until this slide is complete",
                },
            ));
        }
        (!forward && !self.can_previous()).then_some((
            Some(BlockReason::PreviousLocked),
            "Previous is locked on this slide",
        ))
    }
}
