use std::collections::BTreeMap;

use coursecraft_course::{RevisitMode, Slide, SlideTarget};

use super::layers_states::seed_slide_states;
use super::questions::choice_feedback;
use super::{Queue, warn};
use crate::{Clock, Effect, Lightbox, MediaOp, MediaPlaybackState, Player};

impl<'c> Player<'c> {
    /// Where stepping forward (Next only) to play slide `dest` from play
    /// slide `from` lands: when the step crosses into another scene, that
    /// scene's start slide (through the draw expansion); otherwise `dest`
    /// itself. Falls back to `dest` when the start slide is not in the
    /// (possibly partial) play order, so sequential steps inside a preview
    /// subset still move. Previous never uses this: it always goes to the
    /// adjacent slide in play order.
    fn next_scene_entry_position(&self, dest: usize, from: usize) -> usize {
        let scenes = self.play_scenes();
        let dest_scene = scenes.get(dest).copied().flatten();
        let from_scene = scenes.get(from).copied().flatten();
        if dest_scene.is_some()
            && dest_scene != from_scene
            && let Some(start) = dest_scene
                .and_then(|si| self.course.scenes.get(si))
                .and_then(|scene| scene.start_slide_id())
            && let Some(pos) = self.slide_position(start)
        {
            return pos;
        }
        dest
    }

    pub(super) fn jump(&mut self, target: &SlideTarget, q: &mut Queue, out: &mut Vec<Effect>) {
        let cur = self.st.slide;
        if matches!(target, SlideTarget::LastVisited) {
            let mut prev_idx = None;
            while let Some(id) = self.st.visit_history.pop() {
                if let Some(idx) = self.slide_position(&id)
                    && idx != cur
                {
                    prev_idx = Some(idx);
                    break;
                }
            }
            let prev_idx = prev_idx.or_else(|| cur.checked_sub(1));
            if let Some(idx) = prev_idx {
                if self.st.lightbox.is_some() {
                    self.close_lightbox(false, out);
                }
                self.enter_slide_inner(idx, false, q, out);
            } else if self.preview_subset.is_some() {
                self.preview_boundary_hit = true;
            }
            return;
        }
        let idx = match target {
            SlideTarget::Next => cur
                .checked_add(1)
                .filter(|i| *i < self.slides.len())
                .map(|dest| self.next_scene_entry_position(dest, cur)),
            SlideTarget::Previous => cur.checked_sub(1),
            SlideTarget::LastVisited => None,
            SlideTarget::Id(id) => {
                let found = self.slide_position(id);
                if found.is_none() && self.preview_subset.is_none() {
                    warn(out, format!("slide {id:?} does not exist"));
                }
                found
            }
            SlideTarget::Scene(id) => {
                let found = self
                    .course
                    .scenes
                    .iter()
                    .find(|s| s.id == *id)
                    .and_then(|scene| {
                        scene
                            .start_slide_id()
                            .and_then(|start| self.slide_position(start))
                    });
                if found.is_none() && self.preview_subset.is_none() {
                    warn(out, format!("scene {id:?} does not exist"));
                }
                found
            }
        };
        // Next on the last slide / Previous on the first: nothing happens in full playback,
        // or signals the boundary popup in a partial preview.
        if let Some(idx) = idx {
            if self.st.lightbox.is_some() {
                // A jump from inside the box closes it and moves the base slide.
                self.close_lightbox(false, out);
            }
            self.enter_slide(idx, q, out);
        } else if self.preview_subset.is_some() {
            self.preview_boundary_hit = true;
        }
    }

    pub(super) fn enter_slide(&mut self, idx: usize, q: &mut Queue, out: &mut Vec<Effect>) {
        self.enter_slide_inner(idx, true, q, out);
    }

    pub(super) fn enter_slide_inner(
        &mut self,
        idx: usize,
        record_history: bool,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) {
        let Some(slide) = self.slides.get(idx).copied() else {
            warn(out, "slide index out of range");
            return;
        };
        if record_history
            && (self.entered || self.st.started)
            && self.st.slide != idx
            && let Some(prev_slide) = self.slides.get(self.st.slide).copied()
        {
            if self.st.visit_history.len() >= 50 {
                self.st.visit_history.remove(0);
            }
            self.st.visit_history.push(prev_slide.id.clone());
        }
        let already_visited = self.st.visited.contains(&slide.id);
        self.st.answer_required = false;
        self.clear_drag_over_silently();
        if self.entered {
            self.note_timeline_completed();
            self.save_current_slide();
        }
        self.entered = true;
        self.drop_video_window(false, out);
        // Slide exit: every playing or paused media object gets Media { Stop },
        // emitted before slide_entered of the next slide.
        let to_stop: Vec<String> = self.st.media_playback.keys().cloned().collect();
        for obj in to_stop {
            out.push(Effect::Media {
                object: obj,
                op: MediaOp::Stop,
            });
        }
        self.st.media_playback.clear();
        self.st.held_media_ends.clear();
        self.st.media_cut_seek.clear();
        self.st.media_clocks.clear();
        self.st.media_pending_seek.clear();
        self.st.cue_progress.clear();
        self.st.cue_held.clear();
        self.st.cue_layers.clear();
        self.st.muted_videos.clear();
        self.st.video_ended_once.clear();
        let bg_epoch = self.st.epoch;
        self.resume_background_paused_by_video_window(out);
        if self.st.exited || self.st.epoch != bg_epoch {
            q.clear();
            return;
        }

        self.drop_zoom(out);
        self.st.epoch = self.st.epoch.wrapping_add(1);
        self.st.slide_entry_seq = self.st.slide_entry_seq.wrapping_add(1);
        self.st.slide = idx;
        self.refresh_slide_cache();
        // The learner's pause belongs to the slide they paused on.
        self.st.player_paused = false;
        self.st.base = Clock::default();
        self.st.visible_layers.clear();
        self.st.layer_clocks.clear();
        self.st.selected.clear();
        self.st.text_entry.clear();
        self.st.focused_object = None;
        self.st.sequence.clear();
        self.st.matches.clear();
        self.st.word_bank.clear();
        self.st.word_bank_order.clear();
        self.st.hotspot_markers.clear();
        self.st.drops.clear();
        self.st.marker_open = None;
        self.st.panel_offsets.clear();
        self.st.timers.clear();
        self.seed_timers(slide);
        self.seed_cues(
            slide
                .objects
                .iter()
                .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter())),
        );
        self.st.visited.insert(slide.id.clone());
        self.st.running_paths.clear();
        self.st.running_returns.clear();
        self.st.running_emphasis.clear();
        self.st.object_offsets.clear();
        self.st.object_rotations.clear();
        self.st.path_homes.clear();
        self.st.finished_paths.clear();
        self.st.object_positions.clear();
        self.st.intersecting_pairs.clear();
        self.hover_restores.clear();
        if slide.revisit == RevisitMode::Reset {
            // Reset also forgets any saved layer clocks for this slide.
            self.st.saved_slides.remove(&slide.id);
        }
        let states = self
            .st
            .object_states
            .entry(slide.id.clone())
            .or_insert_with(|| {
                let mut map = BTreeMap::new();
                seed_slide_states(slide, &mut map);
                map
            });
        if slide.revisit == RevisitMode::Reset {
            seed_slide_states(slide, states);
        }

        // `resume` restores the base clock, visible layers and layer clocks
        // saved when the learner last left this slide. While reviewing, no
        // layers are restored, so no feedback layers show.
        let reviewing = self.st.reviewing_from.is_some();
        let mut restored_layers = Vec::new();
        if !reviewing
            && slide.revisit == RevisitMode::Resume
            && already_visited
            && let Some(saved) = self.st.saved_slides.get(&slide.id).cloned()
        {
            let mut visible: Vec<String> = saved
                .visible_layers
                .into_iter()
                .filter(|id| slide.layer(id).is_some())
                .collect();
            let authored: Vec<&str> = slide.layers.iter().map(|layer| layer.id.as_str()).collect();
            visible.sort_by_key(|id| {
                authored
                    .iter()
                    .position(|other| other == id)
                    .unwrap_or(usize::MAX)
            });
            for id in &visible {
                let clock = saved.layer_clocks.get(id).copied().unwrap_or_default();
                self.st.layer_clocks.insert(id.clone(), clock);
            }
            self.st.visible_layers = visible.clone();
            self.st.base = saved.base;
            restored_layers = visible;
        }

        out.push(Effect::SlideEntered {
            slide: slide.id.clone(),
        });
        if reviewing {
            // Restore the graded answer state and run no slide-entry
            // triggers or autoplay media.
            if let Some(snapshot) = self.st.review_answers.get(&slide.id).cloned() {
                let question = slide.question.clone();
                self.st.selected = snapshot.selected;
                self.st.text_entry = snapshot.text_entry;
                self.st.sequence = snapshot.sequence;
                self.st.matches = snapshot.matches;
                self.st.word_bank = snapshot.word_bank;
                self.st.word_bank_order = snapshot.word_bank_order;
                self.st.hotspot_markers = snapshot.hotspot_markers;
                self.st.drops = snapshot.drops;
                // Items dropped freely rest where the learner left them.
                for (item, offset) in snapshot.drop_offsets {
                    self.st.object_offsets.insert(item, offset);
                }
                if let Some(q) = &question
                    && q.snap_to_center
                {
                    for (item, target) in self.st.drops.clone() {
                        if let (Some((obj, _)), Some((tobj, _))) =
                            (slide.object(&item), slide.object(&target))
                        {
                            let obj_frame = self.effective_object_frame(obj);
                            let tobj_frame = self.effective_object_frame(tobj);
                            let offset = (
                                tobj_frame.x + tobj_frame.w * 0.5 - obj_frame.w * 0.5 - obj_frame.x,
                                tobj_frame.y + tobj_frame.h * 0.5 - obj_frame.h * 0.5 - obj_frame.y,
                            );
                            if offset.0.is_finite() && offset.1.is_finite() {
                                self.st.object_offsets.insert(item, offset);
                            }
                        }
                    }
                }
            }
            self.check_intersections(q);
            return;
        }
        self.seed_sequence(slide);
        self.seed_word_bank(slide);
        // Starting at a restored clock already past 0 must not replay the
        // start cue or autoplay cues that are behind the learner.
        if self.st.base.ms == 0 {
            self.push_timeline_starts(q, None);
        }
        for id in restored_layers {
            out.push(Effect::LayerShown { layer: id.clone() });
            let clock = self.st.layer_clocks.get(&id).copied().unwrap_or_default();
            if clock.ms == 0 && slide.layer(&id).is_some() {
                self.push_timeline_starts(q, Some(id));
            }
        }
        self.show_locked_question_outcome_layer(slide, q, out);
        self.check_intersections(q);
        // Record the built-ins this slide watches; entering fires no change.
        self.queue_builtin_changes(q);
    }

    pub(super) fn save_current_slide(&mut self) {
        if !self.st.started {
            return;
        }
        let Some(slide) = self.slide() else { return };
        if !self.st.visited.contains(&slide.id) {
            return;
        }
        let slide_id = slide.id.clone();
        let base = self.st.base;
        let visible_layers = self.st.visible_layers.clone();
        let clocks: Vec<(String, Clock)> = visible_layers
            .iter()
            .filter_map(|id| self.st.layer_clocks.get(id).map(|c| (id.clone(), *c)))
            .collect();
        let entry = self.st.saved_slides.entry(slide_id).or_default();
        entry.base = base;
        entry.visible_layers = visible_layers;
        for (id, clock) in clocks {
            entry.layer_clocks.insert(id, clock);
        }
    }

    /// Show `slide` over the current slide. A second call replaces the open
    /// lightbox while keeping the same base slide paused underneath.
    pub(super) fn open_lightbox(&mut self, slide_id: &str, q: &mut Queue, out: &mut Vec<Effect>) {
        let Some(idx) = self.slide_position(slide_id) else {
            if self.preview_subset.is_some() {
                self.preview_boundary_hit = true;
            } else {
                warn(out, format!("slide {slide_id:?} does not exist"));
            }
            return;
        };
        if self.st.lightbox.is_none() {
            if idx == self.st.slide {
                warn(out, "cannot open a lightbox on the current slide");
                return;
            }
            self.clear_drag_over_silently();
            self.drop_video_window(false, out);
            // Pause the base media but remember that it was playing, so closing
            // can resume exactly those objects.
            for (object, state) in &self.st.media_playback {
                if *state == MediaPlaybackState::Playing {
                    out.push(Effect::Media {
                        object: object.clone(),
                        op: MediaOp::Pause,
                    });
                }
            }
            self.resume_media_paused_by_video_window(false, out);
            let bg_epoch = self.st.epoch;
            self.resume_background_paused_by_video_window(out);
            if self.st.exited || self.st.epoch != bg_epoch {
                q.clear();
                return;
            }
            let lb = Lightbox {
                slide: idx,
                base_slide: self.st.slide,
                base_slide_entry_seq: self.st.slide_entry_seq,
                base: self.st.base,
                base_visible_layers: self.st.visible_layers.clone(),
                base_layer_clocks: self.st.layer_clocks.clone(),
                base_media_playback: self.st.media_playback.clone(),
                base_held_media_ends: self.st.held_media_ends.clone(),
                base_media_cut_seek: self.st.media_cut_seek.clone(),
                base_media_clocks: self.st.media_clocks.clone(),
                base_media_pending_seek: self.st.media_pending_seek.clone(),
                base_running_paths: self.st.running_paths.clone(),
                base_running_returns: self.st.running_returns.clone(),
                base_object_offsets: self.st.object_offsets.clone(),
                base_object_rotations: self.st.object_rotations.clone(),
                base_path_homes: self.st.path_homes.clone(),
                base_finished_paths: self.st.finished_paths.clone(),
                base_selected: self.st.selected.clone(),
                base_text_entry: self.st.text_entry.clone(),
                base_sequence: self.st.sequence.clone(),
                base_matches: self.st.matches.clone(),
                base_word_bank: self.st.word_bank.clone(),
                base_word_bank_order: self.st.word_bank_order.clone(),
                base_hotspot_markers: self.st.hotspot_markers.clone(),
                base_drops: self.st.drops.clone(),
                base_marker_open: self.st.marker_open.clone(),
                base_panel_offsets: self.st.panel_offsets.clone(),
                base_object_positions: self.st.object_positions.clone(),
                base_intersecting_pairs: self.st.intersecting_pairs.clone(),
                base_timers: self.st.timers.clone(),
                base_cue_progress: self.st.cue_progress.clone(),
                base_cue_held: self.st.cue_held.clone(),
                base_cue_layers: self.st.cue_layers.clone(),
                base_muted_videos: self.st.muted_videos.clone(),
                base_video_ended_once: self.st.video_ended_once.clone(),
            };
            self.st.lightbox = Some(lb);
        } else {
            if self
                .st
                .lightbox
                .as_ref()
                .is_some_and(|lb| lb.base_slide == idx)
            {
                warn(out, "cannot open a lightbox on the slide under the box");
                return;
            }
            self.clear_drag_over_silently();
            self.drop_video_window(false, out);
            // Replacing: close the old box's media but keep the saved base.
            let old = self
                .st
                .lightbox
                .as_ref()
                .and_then(|lb| self.slides.get(lb.slide))
                .map(|s| s.id.clone());
            for object in self.st.media_playback.keys().cloned().collect::<Vec<_>>() {
                out.push(Effect::Media {
                    object,
                    op: MediaOp::Stop,
                });
            }
            let bg_epoch = self.st.epoch;
            self.resume_background_paused_by_video_window(out);
            if self.st.exited || self.st.epoch != bg_epoch {
                q.clear();
                return;
            }
            if let Some(old) = old {
                out.push(Effect::LightboxClosed { slide: old });
            }
            if let Some(lb) = self.st.lightbox.as_mut() {
                lb.slide = idx;
            }
        }
        self.enter_lightbox_slide(idx, q, out);
    }

    /// Safe resume: an already answered and locked question slide shows its
    /// outcome layer (if not already visible) so its Continue button is available.
    /// Used by normal slide entry and by lightbox entry. Never runs while reviewing.
    fn show_locked_question_outcome_layer(
        &mut self,
        slide: &Slide,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) {
        if self.is_reviewing() {
            return;
        }
        if self.question_locked_on_slide(slide)
            && let (Some(question), Some(answer)) =
                (&slide.question, self.st.answers.get(&slide.id).copied())
        {
            let by_choice = self
                .st
                .review_answers
                .get(&slide.id)
                .and_then(|a| {
                    choice_feedback(question, &a.selected).or_else(|| {
                        // The freeform pick's layer was recorded at grading:
                        // its object state may since have been reset.
                        a.object_feedback_layer.clone()
                    })
                })
                .or_else(|| self.object_feedback_layer(question));
            let outcome = by_choice
                .or_else(|| {
                    if answer.correct {
                        question.correct_layer.clone()
                    } else {
                        question.incorrect_layer.clone()
                    }
                })
                // Only per-choice feedback layers, and the pick is not saved: show a
                // layer for the same outcome, or the learner has no way on.
                .or_else(|| {
                    question
                        .choices
                        .iter()
                        .filter(|c| c.correct == answer.correct)
                        .find_map(|c| c.feedback_layer.clone())
                })
                // Freeform with only per-object feedback layers and no recorded
                // or live `selected` object (e.g. after revisit: reset and a
                // subsequent suspend/resume): pick an entry consistent with
                // `answer.correct` if determinable, else the first entry, so
                // the learner is never stranded without a feedback layer.
                .or_else(|| {
                    if question.kind != coursecraft_course::QuestionKind::Freeform {
                        return None;
                    }
                    question
                        .correct_when
                        .as_ref()
                        .and_then(|cond| {
                            question.object_feedback.iter().find(|entry| {
                                self.eval_freeform_pick(cond, &entry.object, 0) == answer.correct
                            })
                        })
                        .or_else(|| question.object_feedback.first())
                        .map(|entry| entry.layer.clone())
                });
            if let Some(layer) = outcome
                && !self.st.visible_layers.contains(&layer)
            {
                self.show_layer(&layer, q, out);
            }
        }
    }

    fn enter_lightbox_slide(&mut self, idx: usize, q: &mut Queue, out: &mut Vec<Effect>) {
        let Some(slide) = self.slides.get(idx).copied() else {
            warn(out, "slide index out of range");
            return;
        };
        self.drop_zoom(out);
        self.st.epoch = self.st.epoch.wrapping_add(1);
        self.st.slide_entry_seq = self.st.slide_entry_seq.wrapping_add(1);
        self.st.slide = idx;
        self.refresh_slide_cache();
        // The learner's pause belongs to the slide they paused on.
        self.st.player_paused = false;
        self.st.base = Clock::default();
        self.st.visible_layers.clear();
        self.st.layer_clocks.clear();
        self.st.selected.clear();
        self.st.answer_required = false;
        self.st.text_entry.clear();
        self.st.focused_object = None;
        self.st.sequence.clear();
        self.st.matches.clear();
        self.st.word_bank.clear();
        self.st.word_bank_order.clear();
        self.st.hotspot_markers.clear();
        self.st.drops.clear();
        self.st.marker_open = None;
        self.st.panel_offsets.clear();
        self.st.timers.clear();
        self.seed_timers(slide);
        self.st.running_paths.clear();
        self.st.running_returns.clear();
        self.st.running_emphasis.clear();
        self.st.object_offsets.clear();
        self.st.object_rotations.clear();
        self.st.path_homes.clear();
        self.st.finished_paths.clear();
        self.st.object_positions.clear();
        self.st.intersecting_pairs.clear();
        self.hover_restores.clear();
        self.st.media_playback.clear();
        self.st.held_media_ends.clear();
        self.st.media_cut_seek.clear();
        self.st.media_clocks.clear();
        self.st.media_pending_seek.clear();
        self.st.cue_progress.clear();
        self.st.cue_held.clear();
        self.st.cue_layers.clear();
        self.st.muted_videos.clear();
        self.st.video_ended_once.clear();
        self.seed_cues(
            slide
                .objects
                .iter()
                .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter())),
        );
        self.st.visited.insert(slide.id.clone());
        let states = self
            .st
            .object_states
            .entry(slide.id.clone())
            .or_insert_with(|| {
                let mut map = BTreeMap::new();
                seed_slide_states(slide, &mut map);
                map
            });
        if slide.revisit == RevisitMode::Reset {
            seed_slide_states(slide, states);
        }
        self.seed_sequence(slide);
        self.seed_word_bank(slide);
        out.push(Effect::LightboxOpened {
            slide: slide.id.clone(),
        });
        self.push_timeline_starts(q, None);
        self.show_locked_question_outcome_layer(slide, q, out);
        self.check_intersections(q);
    }

    /// Close the open lightbox and restore the base slide's saved runtime.
    ///
    /// `resume_media` sends `Media { Play }` for the base objects that were
    /// playing when the box opened. A jump closes without those plays because
    /// entering the new slide stops them immediately anyway.
    pub(super) fn close_lightbox(&mut self, resume_media: bool, out: &mut Vec<Effect>) {
        let Some(lb) = self.st.lightbox.take() else {
            return;
        };
        self.clear_drag_over_silently();
        self.drop_video_window(false, out);
        // The slide inside the box exits: stop everything it was playing.
        for object in self.st.media_playback.keys().cloned().collect::<Vec<_>>() {
            out.push(Effect::Media {
                object,
                op: MediaOp::Stop,
            });
        }
        if let Some(slide) = self.slides.get(lb.slide) {
            out.push(Effect::LightboxClosed {
                slide: slide.id.clone(),
            });
        }
        self.drop_zoom(out);
        self.st.epoch = self.st.epoch.wrapping_add(1);
        self.st.slide = lb.base_slide;
        self.st.slide_entry_seq = lb.base_slide_entry_seq;
        self.refresh_slide_cache();
        self.st.base = lb.base;
        self.st.visible_layers = lb.base_visible_layers;
        self.st.layer_clocks = lb.base_layer_clocks;
        self.st.media_playback = lb.base_media_playback;
        self.st.held_media_ends = lb.base_held_media_ends;
        self.st.media_cut_seek = lb.base_media_cut_seek;
        self.st.media_clocks = lb.base_media_clocks;
        self.st.media_pending_seek = lb.base_media_pending_seek;
        self.st.running_paths = lb.base_running_paths;
        self.st.running_returns = lb.base_running_returns;
        self.st.running_emphasis.clear();
        self.st.object_offsets = lb.base_object_offsets;
        self.st.object_rotations = lb.base_object_rotations;
        self.st.path_homes = lb.base_path_homes;
        self.st.finished_paths = lb.base_finished_paths;
        self.st.selected = lb.base_selected;
        self.st.answer_required = false;
        self.st.text_entry = lb.base_text_entry;
        self.st.focused_object = None;
        self.st.sequence = lb.base_sequence;
        self.st.matches = lb.base_matches;
        self.st.word_bank = lb.base_word_bank;
        self.st.word_bank_order = lb.base_word_bank_order;
        self.st.hotspot_markers = lb.base_hotspot_markers;
        self.st.drops = lb.base_drops;
        self.st.marker_open = lb.base_marker_open;
        self.st.panel_offsets = lb.base_panel_offsets;
        self.st.object_positions = lb.base_object_positions;
        self.st.intersecting_pairs = lb.base_intersecting_pairs;
        self.hover_restores.clear();
        self.st.timers = lb.base_timers;
        self.st.cue_progress = lb.base_cue_progress;
        self.st.cue_held = lb.base_cue_held;
        self.st.cue_layers = lb.base_cue_layers;
        self.st.muted_videos = lb.base_muted_videos;
        self.st.video_ended_once = lb.base_video_ended_once;
        self.check_intersections(&mut Queue::new());
        if resume_media {
            let epoch = self.st.epoch;
            self.resume_background_paused_by_video_window(out);
            if self.st.exited || self.st.epoch != epoch {
                return;
            }
            let playing: Vec<String> = self
                .st
                .media_playback
                .iter()
                .filter(|(_, state)| **state == MediaPlaybackState::Playing)
                .map(|(object, _)| object.clone())
                .collect();
            for object in playing {
                if self.st.exited || self.st.epoch != epoch {
                    return;
                }
                if self.st.media_playback.get(&object) != Some(&MediaPlaybackState::Playing) {
                    continue;
                }
                if self.materialize_held_end(&object, out) {
                    continue;
                }
                out.push(Effect::Media {
                    object: object.clone(),
                    op: MediaOp::Play,
                });
                self.release_pending_seek(&object, out);
            }
            if self.st.exited || self.st.epoch != epoch {
                return;
            }
            // The learner's pause ended when the lightbox opened, so media it was
            // holding resumes now (unless the author's hold still applies).
            if self
                .st
                .media_playback
                .values()
                .any(|state| *state == MediaPlaybackState::PausedByPlayer)
            {
                self.st.player_paused = true;
                self.set_player_paused(false, out);
            }
        }
    }
}
