//! `restart_course`: start the course again as a new launch with the same draw.
//! See "Restart course" in `docs/spec/triggers.md`.

use coursecraft_course::BACKGROUND_AUDIO_ID;

use super::Queue;
use crate::{Effect, MediaOp, Player, PlayerState};

impl Player<'_> {
    /// Run the four steps of "Restart course": close the lightbox and leave review, stop
    /// every sound and emit `Restarted`, rebuild a fresh state (keeping speed, host,
    /// time spent, slides-viewed reporting and the draw seed), then enter the start slide.
    pub(crate) fn restart_course(&mut self, q: &mut Queue, out: &mut Vec<Effect>) {
        // 1. Lightbox and answer review.
        self.clear_drag_over_silently();
        if self.st.lightbox.is_some() {
            self.close_lightbox(false, out);
        }
        self.drop_video_window(false, out);
        if self.st.reviewing_from.take().is_some() {
            out.push(Effect::ReviewChanged { reviewing: false });
        }
        // 2. Stop every playing media object and the background track.
        for object in self.st.media_playback.keys().cloned().collect::<Vec<_>>() {
            out.push(Effect::Media {
                object,
                op: MediaOp::Stop,
            });
        }
        if !self.st.background.is_idle() || self.st.video_window_paused_bg {
            out.push(Effect::Media {
                object: BACKGROUND_AUDIO_ID.to_owned(),
                op: MediaOp::Stop,
            });
        }
        out.push(Effect::Restarted);
        // 3. A new launch's state. The epoch keeps counting so events queued before the
        // restart (and the rest of this event's triggers) never match the new visit.
        let old = std::mem::take(&mut self.st);
        let start = if self.preview_subset.is_some() {
            match &self.preview_start_slide {
                Some(id) => {
                    crate::draw::position_in_expanded(self.course, &self.slides, old.draw_seed, id)
                        .unwrap_or(0)
                }
                None => 0,
            }
        } else {
            crate::draw::expanded_start(self.course, &self.slides, old.draw_seed)
        };
        self.st = PlayerState {
            started: true,
            slide: start,
            draw_seed: old.draw_seed,
            epoch: old.epoch,
            slide_entry_seq: old.slide_entry_seq,
            variables: self
                .course
                .variables
                .iter()
                .map(|v| (v.name.clone(), v.value.clone()))
                .collect(),
            speed_quarters: old.speed_quarters,
            speed_carry: old.speed_carry,
            host: old.host,
            time_spent: old.time_spent,
            slides_tracking_reported: old.slides_tracking_reported,
            ..PlayerState::default()
        };
        self.entered = false;
        self.hover_restores.clear();
        self.suppress_next_double_click = None;
        q.clear();
        // 4. Enter the start slide as at launch.
        self.enter_slide_inner(start, false, q, out);
        self.start_background(out);
    }
}
