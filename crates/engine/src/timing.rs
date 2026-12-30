//! Timeline timing planning shared by the editor and the engine commands.
//!
//! The math is pure functions over [`Timing`] values and slide objects, so it tests without a
//! window. Edits reach the course through `object.update` (and `slide.update` or `layer.update`
//! when the slide or layer is made longer), sent as one batch: one undo step.

use coursecraft_course::{
    Course, MAX_TIMELINE_DURATION_MS, Object, Rect, Slide, Timing, frames_in_reading_order,
    language_is_right_to_left,
};

/// Shortest bar the timeline makes, in milliseconds (the end must come after the start).
pub const MIN_BAR_MS: u32 = 100;

/// How long an object stays on the timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndMode {
    /// From the start of the slide to its end.
    Always,
    /// From its start to the end of the slide.
    UntilEnd,
    /// From its start for its own length.
    Custom,
}

impl EndMode {
    /// The mode `timing` is in.
    #[must_use]
    pub fn of(timing: &Timing) -> Self {
        if timing.is_whole() {
            Self::Always
        } else if timing.end_ms.is_none() {
            Self::UntilEnd
        } else {
            Self::Custom
        }
    }
}

/// What the Timing dialog asks for. `None` leaves each object's own value alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TimingEdit {
    pub start_ms: Option<u32>,
    pub duration_ms: Option<u32>,
    pub mode: Option<EndMode>,
}

/// The timings a plan changes, and the new length of the slide or layer when it must grow.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TimingPlan {
    /// `(object id, new timing)`, only for objects whose timing changes.
    pub changes: Vec<(String, Timing)>,
    /// The new slide or layer duration when it grows to hold the result.
    pub owner_ms: Option<u32>,
}

fn cap(ms: u32) -> u32 {
    ms.min(MAX_TIMELINE_DURATION_MS)
}

/// A timing whose end is after its start, inside `0..=limit` (`limit` is the slide or layer
/// duration, or the 24 hour cap when the slide may grow).
fn settle(start: u32, end: Option<u32>, limit: u32) -> Timing {
    let limit = limit.max(MIN_BAR_MS);
    let start = start.min(limit - MIN_BAR_MS);
    let end = end.map(|end| end.min(limit).max(start + MIN_BAR_MS));
    Timing {
        start_ms: start,
        end_ms: end,
    }
}

/// The length the slide or layer needs to hold `timings`.
fn needed_ms(timings: &[Timing]) -> u32 {
    timings
        .iter()
        .map(|t| {
            t.end_ms
                .unwrap_or_else(|| t.start_ms.saturating_add(MIN_BAR_MS))
        })
        .max()
        .unwrap_or(0)
}

fn finish(items: &[(String, Timing)], new: Vec<Timing>, owner_ms: u32, extend: bool) -> TimingPlan {
    let owner_new = if extend {
        cap(needed_ms(&new)).max(owner_ms)
    } else {
        owner_ms
    };
    let changes = items
        .iter()
        .zip(new)
        .filter(|((_, old), new)| old != new)
        .map(|((id, _), new)| (id.clone(), new))
        .collect();
    TimingPlan {
        changes,
        owner_ms: (owner_new > owner_ms).then_some(owner_new),
    }
}

/// Apply `edit` to `items`. Starts and ends are clamped to `owner_ms` (the slide or layer
/// duration), or, with `extend`, the slide or layer grows to hold them (up to 24 hours).
#[must_use]
pub fn plan_timing(
    items: &[(String, Timing)],
    owner_ms: u32,
    edit: TimingEdit,
    extend: bool,
) -> TimingPlan {
    let owner_ms = owner_ms.max(MIN_BAR_MS);
    let limit = if extend {
        MAX_TIMELINE_DURATION_MS
    } else {
        owner_ms
    };
    // A typed length means a bar with its own end.
    let mode = edit.mode.or(edit.duration_ms.map(|_| EndMode::Custom));
    let new = items
        .iter()
        .map(|(_, old)| {
            let mode = mode.unwrap_or_else(|| EndMode::of(old));
            let start = if mode == EndMode::Always {
                0
            } else {
                cap(edit.start_ms.unwrap_or(old.start_ms))
            };
            let end = match mode {
                EndMode::Always | EndMode::UntilEnd => None,
                EndMode::Custom => {
                    let length = edit
                        .duration_ms
                        .or_else(|| old.end_ms.map(|end| end.saturating_sub(old.start_ms)))
                        .unwrap_or_else(|| owner_ms.saturating_sub(start))
                        .max(MIN_BAR_MS);
                    Some(cap(start.saturating_add(length)))
                }
            };
            settle(start, end, limit)
        })
        .collect();
    finish(items, new, owner_ms, extend)
}

/// Move every item so it starts at `to_ms`, keeping its length. An end past the slide or layer
/// is cut at it, or, with `extend`, the slide or layer grows.
#[must_use]
pub fn plan_align(
    items: &[(String, Timing)],
    owner_ms: u32,
    to_ms: u32,
    extend: bool,
) -> TimingPlan {
    let owner_ms = owner_ms.max(MIN_BAR_MS);
    let limit = if extend {
        MAX_TIMELINE_DURATION_MS
    } else {
        owner_ms
    };
    let to = cap(to_ms);
    let new = items
        .iter()
        .map(|(_, old)| {
            let end = old.end_ms.map(|end| {
                let length = end.saturating_sub(old.start_ms).max(MIN_BAR_MS);
                cap(to.saturating_add(length))
            });
            settle(to, end, limit)
        })
        .collect();
    finish(items, new, owner_ms, extend)
}

/// End every item at `end_ms`, keeping its start. `None` when there is nothing to end or
/// the end would leave an item shorter than [`MIN_BAR_MS`]. With `extend`, the slide or
/// layer grows to hold the end.
#[must_use]
pub fn plan_end_at(
    items: &[(String, Timing)],
    owner_ms: u32,
    end_ms: u32,
    extend: bool,
) -> Option<TimingPlan> {
    if items.is_empty() {
        return None;
    }
    let end = cap(end_ms);
    if items
        .iter()
        .any(|(_, timing)| timing.start_ms.saturating_add(MIN_BAR_MS) > end)
    {
        return None;
    }
    let owner_ms = owner_ms.max(MIN_BAR_MS);
    let limit = if extend {
        MAX_TIMELINE_DURATION_MS
    } else {
        owner_ms
    };
    let new = items
        .iter()
        .map(|(_, old)| settle(old.start_ms, Some(end), limit))
        .collect();
    Some(finish(items, new, owner_ms, extend))
}

/// One object's contribution to Fit to Longest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FitItem {
    pub timing: Timing,
    /// Length of the media played from `timing.start_ms`, after any trim (audio and video).
    pub media_len_ms: Option<u32>,
}

/// The duration Fit to Longest gives the slide or layer: the end of its longest-running object
/// (an object with no end counts only through its media), and never before the last cue point.
/// `None` when nothing on the timeline has an end.
#[must_use]
pub fn fit_duration_ms(items: &[FitItem], last_cue_ms: u32) -> Option<u32> {
    let longest = items
        .iter()
        .filter_map(|item| match item.timing.end_ms {
            Some(end) => Some(end),
            None => item
                .media_len_ms
                .map(|len| item.timing.start_ms.saturating_add(len)),
        })
        .max()?;
    Some(cap(longest.max(last_cue_ms)).max(MIN_BAR_MS))
}

/// Seconds as a field shows them: up to three decimals, no trailing zeros.
#[must_use]
pub fn format_seconds_field(ms: u32) -> String {
    let text = format!("{:.3}", f64::from(ms) / 1000.0);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A seconds field that holds something other than a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotANumber;

/// Read a seconds field: empty is `Ok(None)` (leave as is), a number is milliseconds (negative
/// counts as 0, anything over 24 hours is cut to it), anything else is `Err`.
pub fn parse_seconds_field(text: &str) -> Result<Option<u32>, NotANumber> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() {
        return Ok(None);
    }
    let seconds: f64 = text.parse().map_err(|_| NotANumber)?;
    if !seconds.is_finite() {
        return Err(NotANumber);
    }
    let ms = (seconds * 1000.0)
        .round()
        .clamp(0.0, f64::from(MAX_TIMELINE_DURATION_MS));
    Ok(Some(ms as u32))
}

/// What the dialog's fields show for `timings`: a value shared by all, else `None` (empty).
#[must_use]
pub fn common_fields(timings: &[Timing]) -> (Option<u32>, Option<u32>, Option<EndMode>) {
    let same = |values: Vec<Option<u32>>| -> Option<u32> {
        let first = values.first().copied().flatten()?;
        values.iter().all(|v| *v == Some(first)).then_some(first)
    };
    let start = same(timings.iter().map(|t| Some(t.start_ms)).collect());
    let duration = same(
        timings
            .iter()
            .map(|t| t.end_ms.map(|end| end.saturating_sub(t.start_ms)))
            .collect(),
    );
    let mode = timings
        .first()
        .map(EndMode::of)
        .filter(|first| timings.iter().all(|t| EndMode::of(t) == *first));
    (start, duration, mode)
}

// ---------------------------------------------------------------------------
// One after another
// ---------------------------------------------------------------------------

/// The order the selected items take in `timing.stagger`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StaggerOrder {
    /// The order of the `objects` list.
    #[default]
    Given,
    /// Reading order: top to bottom, then along each line (right to left in an RTL course).
    Layout,
    /// Back to front: the slide or layer's drawing order.
    Stacking,
}

impl StaggerOrder {
    /// Parse the command parameter.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "given" => Some(Self::Given),
            "layout" => Some(Self::Layout),
            "stacking" => Some(Self::Stacking),
            _ => None,
        }
    }

    /// The command parameter text.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Given => "given",
            Self::Layout => "layout",
            Self::Stacking => "stacking",
        }
    }
}

/// One scheduled item: an object, or a whole group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaggerItem {
    /// The group id, or the object id for an ungrouped object.
    pub id: String,
    /// True when this item is a whole group.
    pub is_group: bool,
    /// Every object it moves, in slide order.
    pub objects: Vec<String>,
    /// The item's new start: the earliest start of its objects.
    pub start_ms: u32,
    /// The item's new end, `None` when any of its objects shows until the end.
    pub end_ms: Option<u32>,
}

/// An object left out of the plan and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaggerLeftOut {
    pub object: String,
    pub reason: &'static str,
}

/// The plan `timing.stagger` carries out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StaggerPlan {
    /// Included items in the order they start.
    pub items: Vec<StaggerItem>,
    /// The new start of every included object, in item order.
    pub starts: Vec<(String, u32)>,
    /// `(object id, new timing)`, only for objects whose timing changes.
    pub changes: Vec<(String, Timing)>,
    /// The new slide or layer duration when it grows.
    pub owner_ms: Option<u32>,
    /// Objects left out, with the reason.
    pub left_out: Vec<StaggerLeftOut>,
}

struct ResolvedItem {
    id: String,
    is_group: bool,
    members: Vec<usize>,
    min_index: usize,
    start_ms: u32,
    frame: Rect,
    locked: Vec<usize>,
}

fn owner_objects<'a>(slide: &'a Slide, layer: Option<&str>) -> Result<(&'a [Object], u32), String> {
    match layer {
        Some(id) => slide
            .layer(id)
            .map(|layer| (layer.objects.as_slice(), layer.duration_ms))
            .ok_or_else(|| format!("layer {id:?} is not on slide {:?}", slide.id)),
        None => Ok((slide.objects.as_slice(), slide.duration_ms)),
    }
}

fn union_frames(objects: &[Object], members: &[usize]) -> Rect {
    let mut left = f32::INFINITY;
    let mut top = f32::INFINITY;
    let mut right = f32::NEG_INFINITY;
    let mut bottom = f32::NEG_INFINITY;
    let mut any = false;
    for index in members {
        let Some(object) = objects.get(*index) else {
            continue;
        };
        let frame = &object.frame;
        if ![frame.x, frame.y, frame.w, frame.h]
            .into_iter()
            .all(f32::is_finite)
        {
            continue;
        }
        left = left.min(frame.x);
        top = top.min(frame.y);
        right = right.max(frame.x + frame.w);
        bottom = bottom.max(frame.y + frame.h);
        any = true;
    }
    if !any || !left.is_finite() || !top.is_finite() || !right.is_finite() || !bottom.is_finite() {
        return Rect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        };
    }
    Rect {
        x: left,
        y: top,
        w: (right - left).max(0.0),
        h: (bottom - top).max(0.0),
    }
}

fn resolve_items(
    slide: &Slide,
    layer: Option<&str>,
    objects: &[Object],
    requested: &[String],
) -> Result<Vec<ResolvedItem>, String> {
    let mut requested_unique: Vec<&String> = Vec::new();
    for id in requested {
        if !requested_unique.contains(&id) {
            requested_unique.push(id);
        }
    }
    let mut items: Vec<ResolvedItem> = Vec::new();
    let mut seen_groups: Vec<String> = Vec::new();
    for id in requested_unique {
        let Some(pos) = objects.iter().position(|object| &object.id == id) else {
            return Err(format!(
                "object {id:?} is not on {} of slide {:?}",
                describe_layer(layer),
                slide.id
            ));
        };
        let Some(object) = objects.get(pos) else {
            continue;
        };
        if let Some(group_id) = object.group.as_deref().filter(|group| !group.is_empty()) {
            if seen_groups.iter().any(|seen| seen == group_id) {
                continue;
            }
            seen_groups.push(group_id.to_owned());
            let members: Vec<usize> = objects
                .iter()
                .enumerate()
                .filter(|(_, member)| member.group.as_deref() == Some(group_id))
                .map(|(index, _)| index)
                .collect();
            let min_index = members.iter().copied().min().unwrap_or(pos);
            let start_ms = members
                .iter()
                .filter_map(|index| objects.get(*index))
                .map(|member| member.timing.start_ms)
                .min()
                .unwrap_or(0);
            let locked = members
                .iter()
                .copied()
                .filter(|index| objects.get(*index).is_some_and(|member| member.locked))
                .collect();
            items.push(ResolvedItem {
                id: group_id.to_owned(),
                is_group: true,
                frame: union_frames(objects, &members),
                members,
                min_index,
                start_ms,
                locked,
            });
        } else {
            items.push(ResolvedItem {
                id: object.id.clone(),
                is_group: false,
                members: vec![pos],
                min_index: pos,
                start_ms: object.timing.start_ms,
                frame: object.frame,
                locked: if object.locked { vec![pos] } else { Vec::new() },
            });
        }
    }
    Ok(items)
}

fn describe_layer(layer: Option<&str>) -> String {
    match layer {
        Some(id) => format!("layer {id:?}"),
        None => "the base layer".to_owned(),
    }
}

/// Number of selected items on `layer` (a group counts once). Unknown ids or an object of
/// another layer are an error.
pub fn stagger_item_count(
    slide: &Slide,
    layer: Option<&str>,
    objects: &[String],
) -> Result<usize, String> {
    let (owner_objects, _) = owner_objects(slide, layer)?;
    let items = resolve_items(slide, layer, owner_objects, objects)?;
    Ok(items.len())
}

/// Plan `timing.stagger`: order the selected objects (or whole groups) and start them in turn.
/// Unknown ids and objects of another layer are an error; locked objects are left out.
pub fn plan_stagger(
    course: &Course,
    slide: &Slide,
    layer: Option<&str>,
    objects: &[String],
    gap_ms: u32,
    start_ms: Option<u32>,
    order: StaggerOrder,
) -> Result<StaggerPlan, String> {
    let (owner_objects, owner_ms) = owner_objects(slide, layer)?;
    let resolved = resolve_items(slide, layer, owner_objects, objects)?;
    let owner_ms = owner_ms.max(MIN_BAR_MS);
    let mut included: Vec<ResolvedItem> = Vec::new();
    let mut left_out: Vec<StaggerLeftOut> = Vec::new();
    for item in resolved {
        if item.locked.is_empty() {
            included.push(item);
            continue;
        }
        for index in &item.members {
            let Some(object) = owner_objects.get(*index) else {
                continue;
            };
            let reason = if item.locked.contains(index) {
                "locked"
            } else {
                "group has a locked object"
            };
            left_out.push(StaggerLeftOut {
                object: object.id.clone(),
                reason,
            });
        }
    }
    if included.is_empty() {
        return Ok(StaggerPlan {
            left_out,
            ..StaggerPlan::default()
        });
    }
    let order_indices: Vec<usize> = match order {
        StaggerOrder::Given => (0..included.len()).collect(),
        StaggerOrder::Layout => {
            let mut z: Vec<usize> = (0..included.len()).collect();
            z.sort_by_key(|&index| {
                included
                    .get(index)
                    .map_or(usize::MAX, |item| item.min_index)
            });
            let frames: Vec<Rect> = z
                .iter()
                .filter_map(|&index| included.get(index).map(|item| item.frame))
                .collect();
            let rtl = course
                .slides_language()
                .is_some_and(language_is_right_to_left);
            frames_in_reading_order(&frames, rtl)
                .into_iter()
                .filter_map(|index| z.get(index).copied())
                .collect()
        }
        StaggerOrder::Stacking => {
            let mut z: Vec<usize> = (0..included.len()).collect();
            z.sort_by_key(|&index| {
                included
                    .get(index)
                    .map_or(usize::MAX, |item| item.min_index)
            });
            z
        }
    };
    let earliest = included.iter().map(|item| item.start_ms).min().unwrap_or(0);
    let base = start_ms.map_or(earliest, cap);
    let gap = cap(gap_ms);
    let mut items: Vec<StaggerItem> = Vec::with_capacity(order_indices.len());
    let mut starts: Vec<(String, u32)> = Vec::new();
    let mut old_timings: Vec<(String, Timing)> = Vec::new();
    let mut new_timings: Vec<Timing> = Vec::new();
    for (step, item_index) in order_indices.iter().enumerate() {
        let Some(item) = included.get(*item_index) else {
            continue;
        };
        let wanted64 = u64::from(base)
            .saturating_add(u64::from(gap).saturating_mul(u64::try_from(step).unwrap_or(u64::MAX)));
        let wanted = u32::try_from(wanted64.min(u64::from(MAX_TIMELINE_DURATION_MS)))
            .unwrap_or(MAX_TIMELINE_DURATION_MS);
        let item_span = item
            .members
            .iter()
            .filter_map(|index| owner_objects.get(*index))
            .map(|object| {
                let offset = object.timing.start_ms.saturating_sub(item.start_ms);
                let length = match object.timing.end_ms {
                    Some(end) => end
                        .saturating_sub(object.timing.start_ms)
                        .clamp(MIN_BAR_MS, MAX_TIMELINE_DURATION_MS),
                    None => MIN_BAR_MS,
                };
                offset.saturating_add(length)
            })
            .max()
            .unwrap_or(MIN_BAR_MS)
            .min(MAX_TIMELINE_DURATION_MS);
        let item_wanted = wanted.min(MAX_TIMELINE_DURATION_MS.saturating_sub(item_span));
        let mut member_starts: Vec<u32> = Vec::new();
        let mut member_ids: Vec<String> = Vec::new();
        let mut all_have_end = true;
        let mut max_end = 0;
        for index in &item.members {
            let Some(object) = owner_objects.get(*index) else {
                continue;
            };
            let old = object.timing;
            let offset = old.start_ms.saturating_sub(item.start_ms);
            let (new_start, new_end) = match old.end_ms {
                Some(end) => {
                    let length = end
                        .saturating_sub(old.start_ms)
                        .clamp(MIN_BAR_MS, MAX_TIMELINE_DURATION_MS);
                    let start = item_wanted
                        .saturating_add(offset)
                        .min(MAX_TIMELINE_DURATION_MS.saturating_sub(length));
                    (start, Some(start.saturating_add(length)))
                }
                None => {
                    let start = item_wanted
                        .saturating_add(offset)
                        .min(MAX_TIMELINE_DURATION_MS - MIN_BAR_MS);
                    (start, None)
                }
            };
            let settled = settle(new_start, new_end, MAX_TIMELINE_DURATION_MS);
            old_timings.push((object.id.clone(), old));
            new_timings.push(settled);
            member_starts.push(settled.start_ms);
            starts.push((object.id.clone(), settled.start_ms));
            member_ids.push(object.id.clone());
            match settled.end_ms {
                Some(end) => max_end = max_end.max(end),
                None => all_have_end = false,
            }
        }
        let item_start = member_starts.into_iter().min().unwrap_or(wanted);
        items.push(StaggerItem {
            id: item.id.clone(),
            is_group: item.is_group,
            objects: member_ids,
            start_ms: item_start,
            end_ms: all_have_end.then_some(max_end),
        });
    }
    let plan = finish(&old_timings, new_timings, owner_ms, true);
    Ok(StaggerPlan {
        items,
        starts,
        changes: plan.changes,
        owner_ms: plan.owner_ms,
        left_out,
    })
}
