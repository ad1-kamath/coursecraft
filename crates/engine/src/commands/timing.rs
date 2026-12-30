//! Timeline timing commands shared by the editor's timing tools.

use serde_json::{Value as Json, json};

use super::{bad, keep_valid, layer_mut, opt, req, slide_mut};
use crate::timing::{StaggerOrder, StaggerPlan, plan_stagger};
use crate::{EngineError, Result, Session};

fn stagger_result(plan: &StaggerPlan) -> Json {
    let starts: Vec<Json> = plan
        .starts
        .iter()
        .map(|(object, start_ms)| json!({ "object": object, "start_ms": start_ms }))
        .collect();
    let left_out: Vec<Json> = plan
        .left_out
        .iter()
        .map(|entry| json!({ "object": entry.object, "reason": entry.reason }))
        .collect();
    let mut result = json!({ "starts": starts, "left_out": left_out });
    if let Some(ms) = plan.owner_ms
        && let Some(map) = result.as_object_mut()
    {
        map.insert("duration_ms".to_owned(), json!(ms));
    }
    result
}

/// `timing.stagger`: start the selected objects (or whole groups) one after another, keeping
/// each object's length and moving what belongs to it. One undo step.
pub(super) fn timing_stagger(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "timing.stagger";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let layer: Option<String> = opt(C, p, "layer")?;
    let objects: Vec<String> = super::object::objects_param(C, p)?;
    let gap_ms: u32 = req(C, p, "gap_ms")?;
    let start_ms: Option<u32> = opt(C, p, "start_ms")?;
    let order = match opt::<String>(C, p, "order")? {
        None => StaggerOrder::Given,
        Some(text) => StaggerOrder::from_id(&text).ok_or_else(|| {
            bad(
                C,
                format!("`order` must be \"given\", \"layout\" or \"stacking\" (was {text:?})"),
            )
        })?,
    };
    let slide = s
        .course
        .slide(&sid)
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
    let plan = plan_stagger(
        &s.course,
        slide,
        layer.as_deref(),
        &objects,
        gap_ms,
        start_ms,
        order,
    )
    .map_err(|message| bad(C, message))?;
    if plan.changes.is_empty() && plan.owner_ms.is_none() {
        s.skip_undo = true;
        return Ok(stagger_result(&plan));
    }
    let moving: Vec<String> = plan.changes.iter().map(|(id, _)| id.clone()).collect();
    let slide = slide_mut(s, &sid)?;
    let anchors = super::object::group_emphasis_anchors(slide, &moving);
    {
        let owner_objects = match layer.as_deref() {
            Some(id) => &mut layer_mut(slide, id)?.objects,
            None => &mut slide.objects,
        };
        for (id, timing) in &plan.changes {
            let object = owner_objects
                .iter_mut()
                .find(|object| object.id == *id)
                .ok_or_else(|| {
                    EngineError::NotFound(format!("object {id:?} is not on slide {sid:?}"))
                })?;
            super::object::shift_effects_with_start(object, timing.start_ms);
            object.timing = *timing;
        }
    }
    super::object::shift_group_emphasis(slide, &anchors)?;
    if let Some(ms) = plan.owner_ms {
        match layer.as_deref() {
            Some(id) => {
                let target = layer_mut(slide, id)?;
                if ms > target.duration_ms {
                    target.duration_ms = ms;
                }
            }
            None => {
                if ms > slide.duration_ms {
                    slide.duration_ms = ms;
                }
            }
        }
    }
    keep_valid(s, was_valid)?;
    Ok(stagger_result(&plan))
}
