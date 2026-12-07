use coursecraft_course::{Event, QuestionKind};

use super::{Queue, warn};
use crate::{Effect, Player};

impl<'c> Player<'c> {
    pub(super) fn check_intersections(&mut self, q: &mut Queue) {
        if !self.slide_cache.has_intersection_trigger {
            return;
        }
        let Some(slide) = self.slide() else { return };
        // Collect all object IDs on the current slide (base objects + visible layers)
        let mut object_ids = Vec::new();
        if !self.base_objects_hidden() {
            for obj in &slide.objects {
                object_ids.push(obj.id.clone());
            }
        }
        for lid in &self.st.visible_layers {
            if let Some(layer) = slide.layer(lid) {
                for obj in &layer.objects {
                    object_ids.push(obj.id.clone());
                }
            }
        }

        let mut current_intersections = std::collections::BTreeSet::new();
        let len = object_ids.len();
        for i in 0..len {
            for j in (i + 1)..len {
                let id_a = match object_ids.get(i) {
                    Some(id) => id,
                    None => continue,
                };
                let id_b = match object_ids.get(j) {
                    Some(id) => id,
                    None => continue,
                };
                let (pair_a, pair_b) = if id_a < id_b {
                    (id_a.clone(), id_b.clone())
                } else {
                    (id_b.clone(), id_a.clone())
                };

                let bounds_a = self.object_current_bounds(&pair_a);
                let bounds_b = self.object_current_bounds(&pair_b);
                if let (Some(a), Some(b)) = (bounds_a, bounds_b) {
                    let overlaps =
                        a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                    if overlaps {
                        current_intersections.insert((pair_a, pair_b));
                    }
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
        let frame = object.frame;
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
            .filter(|id| question.drop_targets.iter().any(|t| t == id))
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
        if return_if_wrong && target_id != correct_target {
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
        let target_frame = target_object.frame;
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
        let offset = if snap {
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
        self.st.drops.insert(item.to_owned(), target_id.clone());
        self.st.object_offsets.insert(item.to_owned(), offset);
        out.push(Effect::ItemDropped {
            item: item.to_owned(),
            target: Some(target_id.clone()),
            offset,
        });
        let states_now = !question.drop_states_on_submit;
        let on_own = target_id == correct_target;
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
        let Some(slide) = self.slide() else { return };
        let Some((object, _)) = slide.object(item) else {
            return;
        };
        let current = self
            .st
            .object_states
            .get(&slide.id)
            .and_then(|m| m.get(item))
            .map(String::as_str);
        let want = match correct {
            Some(true) => "drop_correct",
            Some(false) => "drop_incorrect",
            None => "normal",
        };
        let applies = match correct {
            Some(_) => object.has_state(want),
            None => matches!(current, Some("drop_correct" | "drop_incorrect")),
        };
        if applies {
            self.set_state(item, want, q, out);
        } else if correct.is_some() && matches!(current, Some("drop_correct" | "drop_incorrect")) {
            // The item has only the other drop state: it must not keep it.
            self.set_state(item, "normal", q, out);
        }
    }

    pub(super) fn object_dropped(
        &mut self,
        object_id: &str,
        x: f32,
        y: f32,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) {
        let Some(slide) = self.slide() else { return };
        let Some((obj, layer)) = slide.object(object_id) else {
            warn(
                out,
                format!("draggable object {object_id:?} is not on this slide"),
            );
            return;
        };
        let Some(drag_spec) = &obj.drag else {
            warn(out, format!("object {object_id:?} is not draggable"));
            return;
        };
        if !x.is_finite() || !y.is_finite() {
            warn(out, "drop coordinates must be finite");
            return;
        }
        let frame = obj.frame;
        if !frame.x.is_finite()
            || !frame.y.is_finite()
            || !frame.w.is_finite()
            || !frame.h.is_finite()
        {
            warn(
                out,
                format!("draggable object {object_id:?} has a non-finite frame"),
            );
            return;
        }
        if !self.object_is_live(object_id) {
            warn(
                out,
                format!("draggable object {object_id:?} is not on screen"),
            );
            return;
        }
        // A disabled object, or a base object under a `prevent_base_clicks` layer,
        // ignores the drop silently, like a click.
        if self.object_state(object_id) == Some("disabled")
            || (layer.is_none() && self.base_clicks_prevented_on(slide))
        {
            return;
        }
        let slide_w = self.course.slide_size.w as f32;
        let slide_h = self.course.slide_size.h as f32;
        let obj_w = frame.w.max(0.0);
        let obj_h = frame.h.max(0.0);
        let clamped_x = x.clamp(0.0, (slide_w - obj_w).max(0.0));
        let clamped_y = y.clamp(0.0, (slide_h - obj_h).max(0.0));

        let center_x = clamped_x + obj_w * 0.5;
        let center_y = clamped_y + obj_h * 0.5;

        // Find the first listed target whose current frame contains the object's centre.
        let mut hit_target = None;
        for target_id in &drag_spec.targets {
            if let Some(target_bounds) = self.object_current_bounds(target_id)
                && center_x >= target_bounds.x
                && center_x <= target_bounds.x + target_bounds.w
                && center_y >= target_bounds.y
                && center_y <= target_bounds.y + target_bounds.h
            {
                hit_target = Some((target_id.clone(), target_bounds));
                break;
            }
        }

        let previous = self
            .st
            .object_positions
            .get(object_id)
            .copied()
            .unwrap_or((0.0, 0.0));
        if let Some((target_id, target_bounds)) = hit_target {
            let offset = if drag_spec.snap {
                let target_cx = target_bounds.x + target_bounds.w * 0.5;
                let target_cy = target_bounds.y + target_bounds.h * 0.5;
                let orig_cx = frame.x + obj_w * 0.5;
                let orig_cy = frame.y + obj_h * 0.5;
                (target_cx - orig_cx, target_cy - orig_cy)
            } else {
                (clamped_x - frame.x, clamped_y - frame.y)
            };
            self.st
                .object_positions
                .insert(object_id.to_owned(), offset);
            out.push(Effect::ObjectMoved {
                object: object_id.to_owned(),
                offset,
            });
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
            self.st
                .object_positions
                .insert(object_id.to_owned(), offset);
            out.push(Effect::ObjectMoved {
                object: object_id.to_owned(),
                offset,
            });
        }
        self.check_intersections(q);
    }
}
