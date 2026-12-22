use std::collections::BTreeMap;

use coursecraft_course::{Event, ObjectKind, QuestionKind, RevisitMode, Slide};

use super::{Queue, object_in_timing_window, warn};
use crate::{Clock, Effect, Player};

pub(super) fn seed_slide_states(slide: &Slide, states: &mut BTreeMap<String, String>) {
    for obj in slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
    {
        states.insert(obj.id.clone(), obj.start_state().to_owned());
    }
    for group in slide
        .groups
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.groups.iter()))
        .filter(|g| g.interactive)
    {
        states.insert(group.id.clone(), slide.group_start_state(group).to_owned());
    }
}

impl<'c> Player<'c> {
    /// Save one layer's clock so `revisit: resume` can continue from it.
    pub(super) fn save_layer_clock(&mut self, id: &str) {
        let Some(slide) = self.slide() else { return };
        let slide_id = slide.id.clone();
        let Some(clock) = self.st.layer_clocks.get(id).copied() else {
            return;
        };
        self.st
            .saved_slides
            .entry(slide_id)
            .or_default()
            .layer_clocks
            .insert(id.to_owned(), clock);
    }

    fn reset_layer_states(&mut self, layer_id: &str) {
        let Some(slide) = self.slide() else { return };
        let Some(layer) = slide.layer(layer_id) else {
            return;
        };
        let initial: Vec<(String, String)> = layer
            .objects
            .iter()
            .map(|obj| (obj.id.clone(), obj.start_state().to_owned()))
            .chain(
                layer
                    .groups
                    .iter()
                    .filter(|g| g.interactive)
                    .map(|g| (g.id.clone(), slide.group_start_state(g).to_owned())),
            )
            .collect();
        let mut changed = Vec::new();
        let states = self.st.object_states.entry(slide.id.clone()).or_default();
        for (id, state) in initial {
            if states.insert(id.clone(), state.clone()).as_deref() != Some(state.as_str()) {
                changed.push(id);
            }
        }
        for id in changed {
            self.invalidate_hover_restore(&id);
        }
    }

    /// Whether `unit` (object or interactive group id) belongs to a button set.
    pub(super) fn in_button_set(&self, unit: &str) -> bool {
        self.slide()
            .is_some_and(|slide| slide.button_set_of(unit).is_some())
    }

    /// After `unit` became `selected` through the built-in click rule, send the other
    /// selected members of its button set (same layer) back to `normal`. Peers that are
    /// hidden, disabled or visited are left alone. A group is one unit, so it changes
    /// state once however many members name the set.
    pub(super) fn deselect_button_peers(
        &mut self,
        unit: &str,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) {
        let Some(slide) = self.slide() else { return };
        let peers = slide.button_set_peers(unit);
        for peer in peers {
            if self.object_state(&peer) == Some("selected") {
                self.set_state(&peer, "normal", q, out);
            }
        }
    }

    pub(super) fn show_layer(&mut self, id: &str, q: &mut Queue, out: &mut Vec<Effect>) {
        let Some(layer) = self.layer(id) else {
            warn(out, format!("layer {id:?} is not on this slide"));
            return;
        };
        if self.st.visible_layers.iter().any(|l| l == id) {
            return;
        }
        let saved_clock = self
            .slide()
            .and_then(|slide| self.st.saved_slides.get(&slide.id))
            .and_then(|saved| saved.layer_clocks.get(id))
            .copied();
        let was_base_paused = self.base_timeline_is_paused();
        if layer.hide_other_layers {
            for other in std::mem::take(&mut self.st.visible_layers) {
                self.save_layer_clock(&other);
                self.st.layer_clocks.remove(&other);
                self.stop_layer_media(&other, out);
                out.push(Effect::LayerHidden {
                    layer: other.clone(),
                });
                self.clear_try_again_if_needed(&other, out);
            }
            self.clear_stale_marker(out);
        }
        // `slide.layers` runs back to front, and visible layers stay in that
        // authored order however they were shown. Insert this id in its place
        // instead of appending it in show order.
        let authored: Vec<String> = self
            .slide()
            .map(|slide| slide.layers.iter().map(|layer| layer.id.clone()).collect())
            .unwrap_or_default();
        let position = authored.iter().position(|layer| layer == id);
        let at = position
            .map(|position| {
                self.st
                    .visible_layers
                    .iter()
                    .filter(|other| {
                        authored
                            .iter()
                            .position(|layer| layer == *other)
                            .is_none_or(|index| index < position)
                    })
                    .count()
            })
            .unwrap_or(self.st.visible_layers.len());
        let mut clock = Clock::default();
        match layer.revisit {
            RevisitMode::Auto => {}
            RevisitMode::Reset => self.reset_layer_states(id),
            RevisitMode::Resume => {
                // A layer that hides itself at the end would otherwise come back
                // already ended and never hide again, so it starts over instead.
                if let Some(saved) = saved_clock
                    && !(saved.ended && layer.hide_when_timeline_ends)
                {
                    clock = saved;
                }
            }
        }
        self.st.visible_layers.insert(at, id.to_owned());
        self.st.layer_clocks.insert(id.to_owned(), clock);
        self.clear_stale_marker(out);
        self.seed_cues(layer.objects.iter());
        out.push(Effect::LayerShown {
            layer: id.to_owned(),
        });
        self.update_base_media_pause_state(was_base_paused, out);
        // A resumed clock past 0 must not replay start cues: `timeline_starts`
        // fires only at 0, and ticking on crosses later cues normally. But
        // autoplay media whose timing window contains the resumed clock
        // resumes at the elapsed offset (BH-A10): hiding the layer stopped
        // it, and no later cue would ever restart it.
        if clock.ms == 0 {
            self.push_timeline_starts(q, Some(id.to_owned()));
        } else if !clock.ended {
            let due: Vec<(String, u64)> = layer
                .objects
                .iter()
                .filter_map(|object| {
                    let auto = matches!(
                        object.kind,
                        ObjectKind::Audio { autoplay: true, .. }
                            | ObjectKind::Video {
                                autoplay: true,
                                new_window: false,
                                ..
                            }
                            | ObjectKind::Lottie { autoplay: true, .. }
                    );
                    (auto && object_in_timing_window(object, clock.ms, layer.duration_ms)).then(
                        || {
                            (
                                object.id.clone(),
                                u64::from(clock.ms.saturating_sub(object.timing.start_ms)),
                            )
                        },
                    )
                })
                .collect();
            for (object, elapsed_ms) in due {
                self.start_autoplay(&object, elapsed_ms, out);
            }
        }
    }

    pub(super) fn hide_layer(&mut self, id: &str, out: &mut Vec<Effect>) {
        let before = self.st.visible_layers.len();
        let was_base_paused = self.base_timeline_is_paused();
        self.st.visible_layers.retain(|l| l != id);
        if self.st.visible_layers.len() != before {
            self.save_layer_clock(id);
            self.st.layer_clocks.remove(id);
            self.stop_layer_media(id, out);
            self.clear_stale_marker(out);
            out.push(Effect::LayerHidden {
                layer: id.to_owned(),
            });
            self.update_base_media_pause_state(was_base_paused, out);
            self.clear_try_again_if_needed(id, out);
        }
    }

    pub(super) fn clear_try_again_if_needed(&mut self, id: &str, out: &mut Vec<Effect>) {
        if let Some(slide) = self.slide()
            && !self.question_locked_on_slide(slide)
            && slide
                .question
                .as_ref()
                .and_then(|q| q.try_again_layer.as_deref())
                == Some(id)
        {
            self.st.selected.clear();
            self.st.text_entry.clear();
            self.st.matches.clear();
            self.st.word_bank.fill(None);
            self.st.hotspot_markers.clear();
            for item in self.st.drops.keys() {
                self.st.object_offsets.remove(item);
            }
            self.st.drops.clear();
            self.clear_drag_over_silently();
            // Drag items leave their drop states with their targets.
            let slide_id = slide.id.clone();
            if let Some(states) = self.st.object_states.get_mut(&slide_id) {
                let mut reset: Vec<String> = states
                    .iter()
                    .filter(|(_, s)| matches!(s.as_str(), "drop_correct" | "drop_incorrect"))
                    .map(|(o, _)| o.clone())
                    .collect();
                reset.sort();
                for object in reset.iter().cloned() {
                    states.insert(object.clone(), "normal".to_owned());
                    out.push(Effect::StateChanged {
                        object,
                        state: "normal".to_owned(),
                    });
                }
                for object in reset {
                    self.invalidate_hover_restore(&object);
                }
            }
            // A freeform answer is its objects' states, so the pick goes
            // back to its start state with the rest of the answer.
            if slide
                .question
                .as_ref()
                .is_some_and(|q| q.kind == QuestionKind::Freeform)
            {
                let question = slide.question.as_ref().cloned();
                if let Some(question) = question {
                    let starts: Vec<(String, String)> =
                        super::questions::freeform_answer_objects(&question)
                            .into_iter()
                            .map(|object| {
                                let start = slide
                                    .object(&object)
                                    .map_or("normal", |(obj, _)| obj.start_state())
                                    .to_owned();
                                (object, start)
                            })
                            .collect();
                    let mut changed: Vec<(String, String)> = Vec::new();
                    {
                        let states = self.st.object_states.entry(slide_id).or_default();
                        for (object, start) in starts {
                            if states.get(&object).map(String::as_str) != Some(start.as_str()) {
                                states.insert(object.clone(), start.clone());
                                changed.push((object, start));
                            }
                        }
                    }
                    for (object, start) in changed {
                        out.push(Effect::StateChanged {
                            object: object.clone(),
                            state: start,
                        });
                        self.invalidate_hover_restore(&object);
                    }
                }
            }
        }
    }

    /// Silently clear `marker_open` and `zoom`, and close `video_window` if any
    /// is no longer live or clickable, so Escape is never captured by an invisible
    /// or disabled overlay.
    pub(super) fn clear_stale_marker(&mut self, out: &mut Vec<Effect>) {
        if let Some(open) = self.st.zoom.clone()
            && !self.zoom_target_ok(&open)
        {
            self.st.zoom = None;
        }
        if let Some(open) = self.st.video_window.clone()
            && !self.video_window_target_ok(&open)
        {
            self.drop_video_window(true, out);
        }
        if let Some(open) = self.st.marker_open.clone()
            && (!self.object_is_live(&open)
                || self.object_state(&open) == Some("disabled")
                || self.active_dialog_layer_id().is_some_and(|dialog| {
                    self.slide()
                        .and_then(|slide| slide.object(&open))
                        .and_then(|(_, layer)| layer)
                        != Some(dialog)
                }))
        {
            self.st.marker_open = None;
        }
    }

    pub(super) fn set_state(
        &mut self,
        object: &str,
        state: &str,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) {
        let Some(slide) = self.slide() else { return };
        if let Some((group, _)) = slide
            .interactive_group(object)
            .or_else(|| slide.interactive_group_of_object(object))
        {
            if !slide.group_has_state(&group.id, state) {
                warn(out, format!("group {:?} has no state {state:?}", group.id));
                return;
            }
            let group_id = group.id.clone();
            let states = self.st.object_states.entry(slide.id.clone()).or_default();
            if states.get(&group_id).map(String::as_str) == Some(state) {
                return;
            }
            states.insert(group_id.clone(), state.to_owned());
            self.invalidate_hover_restore(&group_id);
            self.clear_stale_marker(out);
            out.push(Effect::StateChanged {
                object: group_id.clone(),
                state: state.to_owned(),
            });
            self.push(
                q,
                Event::StateChanges {
                    object: group_id,
                    to: Some(state.to_owned()),
                },
            );
            return;
        }
        let Some((obj, _)) = slide.object(object) else {
            warn(out, format!("object {object:?} is not on this slide"));
            return;
        };
        if !obj.has_state(state) {
            warn(out, format!("object {object:?} has no state {state:?}"));
            return;
        }
        let states = self.st.object_states.entry(slide.id.clone()).or_default();
        if states.get(object).map(String::as_str) == Some(state) {
            return;
        }
        states.insert(object.to_owned(), state.to_owned());
        self.invalidate_hover_restore(object);
        self.clear_stale_marker(out);
        out.push(Effect::StateChanged {
            object: object.to_owned(),
            state: state.to_owned(),
        });
        self.push(
            q,
            Event::StateChanges {
                object: object.to_owned(),
                to: Some(state.to_owned()),
            },
        );
    }
}
