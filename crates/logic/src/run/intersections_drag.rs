use coursecraft_course::{DragSpec, Event, QuestionKind, Rect, Slide};

use super::{Queue, warn};
use crate::{Effect, Player};

impl<'c> Player<'c> {
    pub(super) fn check_intersections(&mut self, q: &mut Queue) {
        if self.slide_cache.watched_intersections.is_empty() {
            if !self.st.intersecting_pairs.is_empty() {
                self.st.intersecting_pairs.clear();
            }
            return;
        }
        if self.slide().is_none() {
            return;
        }

        let mut bounds_cache: std::collections::HashMap<&str, Option<coursecraft_course::Rect>> =
            std::collections::HashMap::with_capacity(
                self.slide_cache.watched_intersections.len() * 2,
            );
        let mut current_intersections = std::collections::BTreeSet::new();
        for &(id_a, id_b) in &self.slide_cache.watched_intersections {
            let bounds_a = *bounds_cache
                .entry(id_a)
                .or_insert_with(|| self.object_current_bounds(id_a));
            let bounds_b = *bounds_cache
                .entry(id_b)
                .or_insert_with(|| self.object_current_bounds(id_b));
            if let (Some(a), Some(b)) = (bounds_a, bounds_b) {
                let overlaps =
                    a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                if overlaps {
                    current_intersections.insert((id_a.to_owned(), id_b.to_owned()));
                }
            }
        }

        // Newly intersecting
        for (a, b) in current_intersections.difference(&self.st.intersecting_pairs) {
            self.push(
                q,
                Event::ObjectsIntersect {
                    a: a.clone(),
                    b: b.clone(),
                },
            );
        }

        // Stopped intersecting
        for (a, b) in self
            .st
            .intersecting_pairs
            .difference(&current_intersections)
        {
            self.push(
                q,
                Event::ObjectsStopIntersecting {
                    a: a.clone(),
                    b: b.clone(),
                },
            );
        }

        self.st.intersecting_pairs = current_intersections;
    }

    pub(super) fn drag_dropped(
        &mut self,
        item: &str,
        target: Option<&str>,
        x: f32,
        y: f32,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) {
        self.clear_drag_over(q, out);
        let Some(slide) = self.slide() else { return };
        // A base question under a `prevent_base_clicks` layer ignores input silently.
        if self.base_clicks_prevented_on(slide) {
            return;
        }
        let Some(question) = &slide.question else {
            warn(out, "this slide has no question");
            return;
        };
        if question.kind != QuestionKind::DragDrop {
            warn(out, "drag_dropped does not apply to this question");
            return;
        }
        if !self.question_on_screen(question) {
            warn(out, "the question is not on screen yet");
            return;
        }
        if self.question_locked_on_slide(slide) {
            warn(out, "this question is already answered");
            return;
        }
        if item.is_empty() || !question.drag_items.iter().any(|d| d.item == item) {
            warn(out, format!("drag item {item:?} does not exist"));
            return;
        }
        if !x.is_finite() || !y.is_finite() {
            warn(out, "drag coordinates must be finite");
            return;
        }
        let Some((object, layer)) = slide.object(item) else {
            warn(out, format!("drag item {item:?} is not on this slide"));
            return;
        };
        if layer.is_some() {
            warn(
                out,
                format!("drag item {item:?} is not a base-layer object"),
            );
            return;
        }
        let frame = self.effective_object_frame(object);
        if !frame.x.is_finite()
            || !frame.y.is_finite()
            || !frame.w.is_finite()
            || !frame.h.is_finite()
        {
            warn(out, format!("drag item {item:?} has a non-finite frame"));
            return;
        }
        if !self.object_is_live(item) {
            warn(out, format!("drag item {item:?} is not on screen"));
            return;
        }
        // A disabled item ignores the drop silently, like a click.
        if self.object_state(item) == Some("disabled") {
            return;
        }
        let slide_w = self.course.slide_size.w as f32;
        let slide_h = self.course.slide_size.h as f32;
        let x = x.clamp(0.0, slide_w.max(0.0));
        let y = y.clamp(0.0, slide_h.max(0.0));
        let accepted = target
            .filter(|id| question.drop_targets.iter().any(|t| t == id) && self.object_is_live(id))
            .map(str::to_owned);
        let correct_target = question
            .drag_items
            .iter()
            .find(|d| d.item == item)
            .map(|d| d.target.clone());
        let snap = question.snap_to_center;
        let return_if_wrong = question.return_if_wrong;
        let one_per_target = question.one_per_target;
        let Some(correct_target) = correct_target else {
            warn(out, format!("drag item {item:?} does not exist"));
            return;
        };

        let Some(target_id) = accepted else {
            self.send_home(item, q, out);
            return;
        };
        if return_if_wrong && correct_target.as_ref() != Some(&target_id) {
            self.send_home(item, q, out);
            return;
        }
        let Some((target_object, target_layer)) = slide.object(&target_id) else {
            warn(
                out,
                format!("drop target {target_id:?} is not on this slide"),
            );
            return;
        };
        if target_layer.is_some() {
            warn(
                out,
                format!("drop target {target_id:?} is not a base-layer object"),
            );
            return;
        }
        let target_frame = self.effective_object_frame(target_object);
        if !target_frame.x.is_finite()
            || !target_frame.y.is_finite()
            || !target_frame.w.is_finite()
            || !target_frame.h.is_finite()
        {
            warn(
                out,
                format!("drop target {target_id:?} has a non-finite frame"),
            );
            return;
        }
        let states_now = !question.drop_states_on_submit;
        let on_own = correct_target.as_ref() == Some(&target_id);
        let offset = if snap {
            // Predict the immediate state without reordering drop and state effects.
            let frame = if states_now && let Some(state) = self.drop_state(item, Some(on_own)) {
                object.resolved_frame(state)
            } else {
                frame
            };
            (
                target_frame.x + target_frame.w * 0.5 - frame.w * 0.5 - frame.x,
                target_frame.y + target_frame.h * 0.5 - frame.h * 0.5 - frame.y,
            )
        } else {
            (x - frame.x, y - frame.y)
        };
        if !offset.0.is_finite() || !offset.1.is_finite() {
            warn(out, "drag offset is not finite");
            return;
        }
        let bumped: Vec<String> = if one_per_target {
            self.st
                .drops
                .iter()
                .filter(|(other, sitting)| other.as_str() != item && sitting.as_str() == target_id)
                .map(|(other, _)| other.clone())
                .collect()
        } else {
            Vec::new()
        };
        for other in &bumped {
            self.st.drops.remove(other);
            self.st.object_offsets.remove(other);
        }
        self.st.answer_required = false;
        self.st.drops.insert(item.to_owned(), target_id.clone());
        self.st.object_offsets.insert(item.to_owned(), offset);
        out.push(Effect::ItemDropped {
            item: item.to_owned(),
            target: Some(target_id.clone()),
            offset,
        });
        for other in bumped {
            out.push(Effect::ItemDropped {
                item: other.clone(),
                target: None,
                offset: (0.0, 0.0),
            });
            self.set_drop_state(&other, None, q, out);
        }
        if states_now {
            self.set_drop_state(item, Some(on_own), q, out);
        }
        self.push(
            q,
            Event::DroppedOn {
                object: item.to_owned(),
                target: target_id,
            },
        );
        self.check_intersections(q);
    }

    fn send_home(&mut self, item: &str, q: &mut Queue, out: &mut Vec<Effect>) {
        self.st.answer_required = false;
        self.st.drops.remove(item);
        self.st.object_offsets.remove(item);
        out.push(Effect::ItemDropped {
            item: item.to_owned(),
            target: None,
            offset: (0.0, 0.0),
        });
        self.set_drop_state(item, None, q, out);
        self.check_intersections(q);
    }

    /// A drag item's built-in drop state: `drop_correct` or `drop_incorrect` once it
    /// sits on a target (`Some(correct)`), only when the item defines that state;
    /// back to `normal` when it leaves its target (`None`), only from those two.
    pub(super) fn set_drop_state(
        &mut self,
        item: &str,
        correct: Option<bool>,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) {
        if let Some(state) = self.drop_state(item, correct) {
            self.set_state(item, state, q, out);
        }
    }

    fn drop_state(&self, item: &str, correct: Option<bool>) -> Option<&'static str> {
        let slide = self.slide()?;
        let (object, _) = slide.object(item)?;
        let want = match correct {
            Some(true) => "drop_correct",
            Some(false) => "drop_incorrect",
            None => "normal",
        };
        if correct.is_some() && object.has_state(want) {
            Some(want)
        } else if matches!(
            self.object_state(item),
            Some("drop_correct" | "drop_incorrect")
        ) {
            // Sent home or missing the new drop state: leave the previous drop state.
            Some("normal")
        } else {
            None
        }
    }

    fn freeform_drop_source(
        &self,
        object_id: &str,
        x: f32,
        y: f32,
        out: &mut Vec<Effect>,
    ) -> Option<(&'c Slide, &'c DragSpec, Rect)> {
        let slide = self.slide()?;
        let Some((obj, layer)) = slide.object(object_id) else {
            warn(
                out,
                format!("draggable object {object_id:?} is not on this slide"),
            );
            return None;
        };
        let Some(drag_spec) = &obj.drag else {
            warn(out, format!("object {object_id:?} is not draggable"));
            return None;
        };
        if !x.is_finite() || !y.is_finite() {
            warn(out, "drop coordinates must be finite");
            return None;
        }
        let frame = self.effective_object_frame(obj);
        if !frame.x.is_finite()
            || !frame.y.is_finite()
            || !frame.w.is_finite()
            || !frame.h.is_finite()
        {
            warn(
                out,
                format!("draggable object {object_id:?} has a non-finite frame"),
            );
            return None;
        }
        if !self.object_is_live(object_id) {
            warn(
                out,
                format!("draggable object {object_id:?} is not on screen"),
            );
            return None;
        }
        // A disabled object, or an object blocked by a modal or dialog layer,
        // ignores the drop silently, like a click.
        if self.object_state(object_id) == Some("disabled")
            || self.layer_input_blocked_id_on(slide, layer)
        {
            return None;
        }
        Some((slide, drag_spec, frame))
    }

    pub(super) fn object_dropped(
        &mut self,
        object_id: &str,
        x: f32,
        y: f32,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) {
        let Some((slide, drag_spec, frame)) = self.freeform_drop_source(object_id, x, y, out)
        else {
            self.clear_drag_over(q, out);
            return;
        };
        let state_scale = slide
            .object(object_id)
            .map_or(1.0, |(obj, _)| self.effective_object_state_scale(obj));
        let slide_w = self.course.slide_size.w as f32;
        let slide_h = self.course.slide_size.h as f32;
        let obj_w = frame.w.max(0.0);
        let obj_h = frame.h.max(0.0);
        let clamped_x = clamp_scaled_axis(x, obj_w, state_scale, slide_w);
        let clamped_y = clamp_scaled_axis(y, obj_h, state_scale, slide_h);

        let center_x = clamped_x + obj_w * 0.5;
        let center_y = clamped_y + obj_h * 0.5;

        // Find the first listed target whose visible frame contains the object's centre.
        let mut hit_target = None;
        if center_x.is_finite() && center_y.is_finite() {
            for target_id in &drag_spec.targets {
                if target_id == object_id {
                    continue;
                }
                if let Some((_, layer)) = slide.object(target_id)
                    && !self.layer_input_blocked_id_on(slide, layer)
                    && let Some(target_bounds) = self.object_scaled_bounds(target_id)
                    && center_x >= target_bounds.x
                    && center_x <= target_bounds.x + target_bounds.w
                    && center_y >= target_bounds.y
                    && center_y <= target_bounds.y + target_bounds.h
                {
                    hit_target = Some((target_id.clone(), target_bounds));
                    break;
                }
            }
        }

        // Hit-test the visible drag_over frame before restoring the prior state.
        self.clear_drag_over(q, out);
        let previous = self
            .st
            .object_positions
            .get(object_id)
            .copied()
            .unwrap_or((0.0, 0.0));
        if let Some((target_id, hit_bounds)) = hit_target {
            let offset = if drag_spec.snap {
                let snap_bounds = self.object_scaled_bounds(&target_id).unwrap_or(hit_bounds);
                let target_cx = snap_bounds.x + snap_bounds.w * 0.5;
                let target_cy = snap_bounds.y + snap_bounds.h * 0.5;
                let orig_cx = frame.x + obj_w * 0.5;
                let orig_cy = frame.y + obj_h * 0.5;
                (target_cx - orig_cx, target_cy - orig_cy)
            } else {
                (clamped_x - frame.x, clamped_y - frame.y)
            };
            if offset.0.is_finite() && offset.1.is_finite() {
                self.st
                    .object_positions
                    .insert(object_id.to_owned(), offset);
                out.push(Effect::ObjectMoved {
                    object: object_id.to_owned(),
                    offset,
                });
            }
            out.push(Effect::ObjectDropped {
                object: object_id.to_owned(),
                target: target_id.clone(),
            });
            self.push(
                q,
                Event::DroppedOn {
                    object: object_id.to_owned(),
                    target: target_id,
                },
            );
        } else if drag_spec.return_on_miss {
            // Back to where it was before this drag, which may itself be a
            // position from an earlier drop.
            out.push(Effect::ObjectMoved {
                object: object_id.to_owned(),
                offset: previous,
            });
        } else {
            let offset = (clamped_x - frame.x, clamped_y - frame.y);
            if offset.0.is_finite() && offset.1.is_finite() {
                self.st
                    .object_positions
                    .insert(object_id.to_owned(), offset);
                out.push(Effect::ObjectMoved {
                    object: object_id.to_owned(),
                    offset,
                });
            }
        }
        self.check_intersections(q);
    }

    pub(super) fn clear_drag_over(&mut self, q: &mut Queue, out: &mut Vec<Effect>) {
        let Some((tid, prev)) = self.st.drag_over.take() else {
            return;
        };
        if self.object_state(&tid) == Some("drag_over") {
            self.set_state(&tid, &prev, q, out);
        }
    }

    pub(super) fn clear_drag_over_silently(&mut self) {
        let Some((tid, prev)) = self.st.drag_over.take() else {
            return;
        };
        let Some(slide) = self.slide() else {
            return;
        };
        let slide_id = slide.id.clone();
        let state_key = slide
            .interactive_group_of_object(&tid)
            .map_or(tid, |(g, _)| g.id.clone());
        if let Some(states) = self.st.object_states.get_mut(&slide_id)
            && states.get(&state_key).map(String::as_str) == Some("drag_over")
        {
            states.insert(state_key.clone(), prev);
            self.invalidate_hover_restore(&state_key);
        }
    }

    fn drag_over_allowed_targets<'a>(
        &'a self,
        slide: &'a coursecraft_course::Slide,
        item: &str,
    ) -> Option<&'a [String]> {
        if !self.object_is_live(item) || self.object_state(item) == Some("disabled") {
            return None;
        }
        if let Some(question) = &slide.question
            && question.kind == QuestionKind::DragDrop
            && self.question_on_screen(question)
            && !self.question_locked_on_slide(slide)
            && !self.base_clicks_prevented_on(slide)
            && question.drag_items.iter().any(|d| d.item == item)
        {
            return Some(&question.drop_targets);
        }
        if let Some((obj, layer)) = slide.object(item)
            && let Some(spec) = &obj.drag
            && !self.layer_input_blocked_id_on(slide, layer)
        {
            return Some(&spec.targets);
        }
        None
    }

    pub(super) fn drag_over(
        &mut self,
        item: &str,
        target: Option<&str>,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) {
        let Some(tid) = target else {
            self.clear_drag_over(q, out);
            return;
        };
        let Some(slide) = self.slide() else { return };
        let valid = tid != item
            && self
                .drag_over_allowed_targets(slide, item)
                .is_some_and(|targets| targets.iter().any(|t| t == tid))
            && slide.object(tid).is_some_and(|(obj, layer)| {
                !self.layer_input_blocked_id_on(slide, layer)
                    && obj.has_state("drag_over")
                    && self.object_is_live(tid)
                    && !matches!(self.object_state(tid), Some("disabled" | "hidden"))
            });
        if !valid {
            self.clear_drag_over(q, out);
            return;
        }
        if self
            .st
            .drag_over
            .as_ref()
            .is_some_and(|(cur, _)| cur == tid)
        {
            return;
        }
        self.clear_drag_over(q, out);
        if matches!(
            self.object_state(tid),
            Some("drag_over" | "disabled" | "hidden")
        ) {
            return;
        }
        let prev = self.object_state(tid).unwrap_or("normal").to_owned();
        self.st.drag_over = Some((tid.to_owned(), prev));
        self.set_state(tid, "drag_over", q, out);
    }
}

/// Clamp one drop-coordinate axis so the visible scaled frame stays inside the slide,
/// falling back to unscaled clamping if scaling overflows `f32`.
fn clamp_scaled_axis(pos: f32, obj_size: f32, state_scale: f32, slide_size: f32) -> f32 {
    let vis_size = obj_size * state_scale;
    let pad = (vis_size - obj_size) * 0.5;
    if vis_size.is_finite() && pad.is_finite() {
        let vis_pos = pos - pad;
        let max_vis = (slide_size - vis_size).max(0.0);
        if vis_pos.is_finite() && max_vis.is_finite() {
            let clamped = vis_pos.clamp(0.0, max_vis) + pad;
            if clamped.is_finite() {
                return clamped;
            }
        }
    }
    pos.clamp(0.0, (slide_size - obj_size).max(0.0))
}
