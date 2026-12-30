//! Object geometry, layout, grouping, duplication/paste, transforms, look,
//! visual styling, specialized kinds, crop, captions, and media commands.

use std::collections::{BTreeMap, BTreeSet};

use coursecraft_course::{
    Action, Autofit, Backdrop, CaptionTrack, ClipMap, Color, ComponentCopy, Condition, Course,
    CropRect, Cue, EditTimeMap, Effect3d, Event, FillStyle, Glow, Glue, Group, HotspotObjectShape,
    MAX_CAPTION_TRACKS, MAX_MEDIA_CUTS, MAX_MEDIA_SPLITS, MAX_TRIM_MS, MIN_MEDIA_CUT_MS,
    MIN_MEDIA_KEPT_MS, MediaCompression, MediaCut, MediaEdit, Object, ObjectKind, Outline,
    PATH_MAX_POINTS, PathPoint, PictureAdjust, PictureFrame, PlaceholderKind, RadioOption, Rect,
    Reflection, Shadow, ShapeKind, Slide, StateDef, TextRun, TextStyle, Timing, Trigger,
    TriggerOrigin, Trim, VideoControls, WebSource, is_language_tag_valid, is_safe_media_path,
    shape_allows_text, validate_media_edits,
};
use serde_json::{Value as Json, json};

use super::language::{SameItem, item_origins, move_texts, reordered};
use super::{
    MAX_DURATION_MS, bad, clamp_frame, fresh_id, fresh_id_in, keep_valid, kind_prefix, layer_mut,
    obj, opt, remap_object_glue, remap_object_glues, remap_trigger, remove_dangling_triggers, req,
    slide_mut, text, validate_id,
};
use crate::{EngineError, Result, Session};

/// Validate an object's frame coordinates and dimensions for `object.add` and
/// `object.set_frame`, matching `object.paste`'s ±100000 coordinate bounds and
/// positive-size requirement while keeping horizontal/vertical lines, open
/// paths, and non-visual audio objects working.
fn validate_object_frame(cmd: &str, frame: Rect, kind: &ObjectKind) -> Result<()> {
    let max = coursecraft_course::MAX_OBJECT_FRAME_SIZE;
    if ![frame.x, frame.y, frame.w, frame.h]
        .iter()
        .all(|v| v.is_finite())
        || frame.w < 0.0
        || frame.h < 0.0
        || frame.x.abs() > max
        || frame.y.abs() > max
        || frame.w > max
        || frame.h > max
    {
        return Err(bad(
            cmd,
            "object frame values must be finite, non-negative and within ±100000",
        ));
    }
    let dims_ok = match kind {
        ObjectKind::Audio { .. } => true,
        ObjectKind::Shape { shape, .. } if !coursecraft_course::shape_allows_text(*shape) => {
            frame.w > 0.0 || frame.h > 0.0
        }
        ObjectKind::Path { path } if !path.closed => frame.w > 0.0 || frame.h > 0.0,
        _ => frame.w > 0.0 && frame.h > 0.0,
    };
    if !dims_ok {
        return Err(bad(
            cmd,
            "object frame width and height must be greater than 0",
        ));
    }
    Ok(())
}

fn validate_kind_text(cmd: &str, kind: &ObjectKind) -> Result<()> {
    let text_len = match kind {
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => {
            let runs_len = shape_text
                .runs
                .iter()
                .fold(0usize, |acc, r| acc.saturating_add(r.text.len()));
            shape_text.text.len().max(runs_len)
        }
        ObjectKind::Text { text, runs, .. } => {
            let runs_len = runs
                .iter()
                .fold(0usize, |acc, r| acc.saturating_add(r.text.len()));
            text.len().max(runs_len)
        }
        _ => 0,
    };
    if text_len > super::MAX_TEXT {
        return Err(bad(
            cmd,
            format!("text is longer than {} bytes", super::MAX_TEXT),
        ));
    }
    Ok(())
}

// ObjectKind deserialization clamps the size before we can check it.
pub(super) fn check_handle_input(cmd: &str, p: &Json) -> Result<()> {
    if p["kind"]["handle_size"]
        .as_f64()
        .is_some_and(|n| !(n as f32).is_finite())
    {
        return Err(bad(cmd, "kind.handle_size must be finite"));
    }
    Ok(())
}

pub(super) fn normalize_slider_handle_size(kind: &mut ObjectKind) {
    if let ObjectKind::Slider { handle_size, .. } = kind
        && let Some(v) = *handle_size
        && (v - coursecraft_course::DEFAULT_SLIDER_HANDLE_SIZE).abs() <= f32::EPSILON
    {
        *handle_size = None;
    }
}

pub(super) fn object_add(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.add";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let layer: Option<String> = opt(C, p, "layer")?;
    check_handle_input(C, p)?;
    let mut kind: ObjectKind = req(C, p, "kind")?;
    if let ObjectKind::Web {
        source: WebSource::Url { url },
        ..
    } = &mut kind
        && let Some(clean) = coursecraft_course::normalize_web_url(url)
    {
        *url = clean;
    }
    clamp_shape_adjust(&mut kind);
    normalize_slider_handle_size(&mut kind);
    validate_kind_text(C, &kind)?;
    refuse_spotlight_on_master(C, s, &sid, &kind)?;
    let placeholder: Option<PlaceholderKind> = opt(C, p, "placeholder")?;
    check_new_placeholder(C, s, &sid, layer.as_deref(), &kind, placeholder)?;
    let linked_spotlight =
        matches!(&kind, ObjectKind::Spotlight { targets, .. } if !targets.is_empty());
    let mut frame: Rect = if linked_spotlight {
        // The frame of a linked spotlight is the union of its targets, set below.
        opt(C, p, "frame")?.unwrap_or(Rect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        })
    } else {
        req(C, p, "frame")?
    };
    if let ObjectKind::Text {
        text,
        style,
        runs,
        paragraphs,
        autofit,
        point_text,
        ..
    } = &mut kind
    {
        if *point_text {
            style.wrap = false;
            *autofit = Autofit::None;
            super::text::fit_point_text_frame(
                &mut frame,
                text,
                runs,
                style,
                paragraphs,
                super::text::parse_measured_size(p),
                true,
            );
        } else if *autofit == Autofit::Grow {
            super::text::fit_grow_text_frame(
                &mut frame,
                text,
                runs,
                style,
                paragraphs,
                super::text::parse_measured_size(p),
                true,
            );
        }
    }
    let name: Option<String> = opt(C, p, "name")?;
    let timing: Option<Timing> = opt(C, p, "timing")?;
    let id: Option<String> = opt(C, p, "id")?;
    let opacity: f32 = opt(C, p, "opacity")?.unwrap_or(1.0);
    if !opacity.is_finite() || !(0.0..=1.0).contains(&opacity) {
        return Err(bad(C, "opacity must be finite and within 0..=1"));
    }
    let shadow: Option<Shadow> = opt(C, p, "shadow")?;
    let glow: Option<Glow> = opt(C, p, "glow")?;
    let mut states: Vec<StateDef> = opt(C, p, "states")?.unwrap_or_default();
    if states.len() > coursecraft_course::MAX_STATES_PER_OBJECT {
        return Err(bad(
            C,
            format!(
                "an object may have at most {} states",
                coursecraft_course::MAX_STATES_PER_OBJECT
            ),
        ));
    }
    {
        let mut seen = BTreeSet::new();
        for (i, state) in states.iter_mut().enumerate() {
            super::object_states::check_frame_input(C, &p["states"][i])?;
            state.name = super::object_states::validate_state_name(C, &state.name)?;
            if !seen.insert(state.name.clone()) {
                return Err(bad(C, format!("duplicate state name {:?}", state.name)));
            }
            super::state_checks::validate_state_def(C, state)?;
        }
    }
    let follow_before = if layer.is_none() {
        super::slide::TitleFollowBefore::capture(&s.course, &sid)
    } else {
        None
    };
    let linked = super::master_link_ids(&s.course, &sid);
    let slide = slide_mut(s, &sid)?;
    let mut timing = timing;
    let mut spotlight_defaults = false;
    if let ObjectKind::Spotlight {
        targets,
        shape,
        opacity,
        padding,
        ..
    } = &mut kind
    {
        *opacity = super::spotlight::clamp_opacity(*opacity);
        *padding = super::spotlight::clamp_padding(*padding);
        spotlight_defaults = true;
        if targets.is_empty() {
            if shape.is_none() {
                return Err(bad(C, "a spotlight without targets needs a `shape`"));
            }
        } else {
            *targets = super::spotlight::check_targets(C, slide, layer.as_deref(), targets)?;
            let scope = layer_objects_ref(slide, layer.as_deref())?;
            if let Some(union) = super::spotlight::union_of_targets(scope, targets) {
                frame = union;
            }
            if timing.is_none()
                && let Some(start_ms) = super::spotlight::earliest_start(scope, targets)
            {
                timing = Some(Timing {
                    start_ms,
                    end_ms: None,
                });
            }
        }
    }
    validate_object_frame(C, frame, &kind)?;
    let id = match id {
        Some(custom) => {
            validate_id(C, &custom)?;
            if slide.local_ids().any(|existing| existing == custom) {
                return Err(EngineError::Invalid(format!(
                    "object id {custom:?} already exists on slide {sid:?}"
                )));
            }
            custom
        }
        None => fresh_id(
            super::kind_prefix(&kind),
            slide.local_ids().chain(linked.iter().map(String::as_str)),
        ),
    };
    let o = Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: id.clone(),
        name: text(C, name.unwrap_or_default(), "name")?,
        kind,
        frame,
        timing: timing.unwrap_or_default(),
        entrance: spotlight_defaults.then(super::spotlight::default_fade),
        exit: spotlight_defaults.then(super::spotlight::default_fade),
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        states,
        initial_state: "normal".into(),
        state_transition_ms: 0,
        focus_order: None,
        decorative: spotlight_defaults,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity,
        shadow,
        backdrop: None,
        glow,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder,
        stretch: false,
    };
    match layer {
        Some(l) => layer_mut(slide, &l)?.objects.push(o),
        None => {
            slide.objects.push(o);
            if let Some(follow) = follow_before {
                follow.apply(&mut s.course, &sid, &id);
            }
        }
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

/// A master draws in the editor only, never in the player's veil pass, so it holds no
/// spotlight.
fn refuse_spotlight_on_master(cmd: &str, s: &Session, sid: &str, kind: &ObjectKind) -> Result<()> {
    if matches!(kind, ObjectKind::Spotlight { .. }) && s.course.master(sid).is_some() {
        return Err(bad(cmd, MASTER_SPOTLIGHT));
    }
    if matches!(kind, ObjectKind::Chart { .. }) && s.course.master(sid).is_some() {
        return Err(bad(cmd, MASTER_CHART));
    }
    Ok(())
}

const MASTER_SPOTLIGHT: &str = "a master cannot hold a spotlight; add it to a slide instead";
const MASTER_CHART: &str = "Charts can't be placed on a slide master.";

/// A placeholder may only be created on a master (never on a slide or a layer),
/// its object kind must match the placeholder kind, and a master holds at most
/// one title placeholder.
fn check_new_placeholder(
    cmd: &str,
    s: &Session,
    sid: &str,
    layer: Option<&str>,
    kind: &ObjectKind,
    placeholder: Option<PlaceholderKind>,
) -> Result<()> {
    let Some(ph) = placeholder else {
        return Ok(());
    };
    if layer.is_some() {
        return Err(bad(
            cmd,
            "a placeholder cannot be added to a layer; placeholders live on a master",
        ));
    }
    let Some(master) = s.course.master(sid) else {
        return Err(bad(cmd, "placeholders can only be added on a master"));
    };
    if !ph.matches_kind(kind) {
        return Err(bad(
            cmd,
            format!("`kind` does not match a {} placeholder", ph.id()),
        ));
    }
    if ph == PlaceholderKind::Title
        && master
            .objects
            .iter()
            .any(|object| object.placeholder == Some(PlaceholderKind::Title))
    {
        return Err(bad(
            cmd,
            format!("master {sid:?} already has a title placeholder"),
        ));
    }
    Ok(())
}

/// Parse and check `object.update`'s `placeholder` field: absent keeps, `null`
/// clears, a kind string sets it (master only, matching kind, one title per
/// master). Checked against the immutable course, before the mutable borrow.
fn placeholder_update_for(
    cmd: &str,
    s: &Session,
    sid: &str,
    oid: &str,
    kind: &Option<ObjectKind>,
    map: &serde_json::Map<String, Json>,
) -> Result<Option<Option<PlaceholderKind>>> {
    let ph = match map.get("placeholder") {
        None => return Ok(None),
        Some(Json::Null) => None,
        Some(Json::String(raw)) => Some(PlaceholderKind::from_id(raw.trim()).ok_or_else(|| {
            bad(
                cmd,
                format!(
                    "`placeholder` must be \"text\", \"picture\", \"media\", \"content\" or \"title\" (was {raw:?})"
                ),
            )
        })?),
        Some(_) => {
            return Err(bad(
                cmd,
                "`placeholder`: expected a kind string or null",
            ));
        }
    };
    let Some(ph) = ph else {
        return Ok(Some(None));
    };
    if s.course.slide(sid).is_none() {
        // `slide_mut` reports the unknown slide next, as before.
        return Ok(Some(Some(ph)));
    }
    let on_layer = s
        .course
        .slide(sid)
        .and_then(|slide| slide.object(oid))
        .is_some_and(|(_, layer)| layer.is_some());
    if on_layer || s.course.master(sid).is_none() {
        return Err(bad(cmd, "placeholders are only allowed on a master"));
    }
    let kind_ok = match kind {
        Some(k) => ph.matches_kind(k),
        None => s
            .course
            .slide(sid)
            .and_then(|slide| slide.object(oid))
            .is_some_and(|(object, _)| ph.matches_kind(&object.kind)),
    };
    if !kind_ok {
        return Err(bad(
            cmd,
            format!("`kind` does not match a {} placeholder", ph.id()),
        ));
    }
    if ph == PlaceholderKind::Title
        && s.course.master(sid).is_some_and(|master| {
            master.objects.iter().any(|object| {
                object.placeholder == Some(PlaceholderKind::Title) && object.id != oid
            })
        })
    {
        return Err(bad(
            cmd,
            format!("master {sid:?} already has a title placeholder"),
        ));
    }
    Ok(Some(Some(ph)))
}

/// Clamp shape adjustment values to the kind's limits before storing them.
fn clamp_shape_adjust(kind: &mut ObjectKind) {
    if let ObjectKind::Shape { shape, adjust, .. } = kind {
        *adjust = coursecraft_course::clamp_adjust(*shape, adjust);
    }
}

pub(super) fn find_object_mut<'a>(slide: &'a mut Slide, id: &str) -> Result<&'a mut Object> {
    let sid = slide.id.clone();
    slide
        .objects
        .iter_mut()
        .chain(slide.layers.iter_mut().flat_map(|l| l.objects.iter_mut()))
        .find(|o| o.id == id)
        .ok_or_else(|| EngineError::NotFound(format!("object {id:?} is not on slide {sid:?}")))
}

/// True when the `kind` given to `object.update` has no `text_style` key.
fn kind_omits_text_style(p: &Json) -> bool {
    p.get("kind")
        .and_then(Json::as_object)
        .is_some_and(|k| !k.contains_key("text_style"))
}

/// A hand edit that leaves out `text_style` keeps the link to the named style.
fn keep_text_style_link(old: &ObjectKind, new: &mut ObjectKind, omitted: bool) {
    if !omitted {
        return;
    }
    if let (
        ObjectKind::Text {
            text_style: Some(link),
            ..
        },
        ObjectKind::Text {
            text_style: slot @ None,
            ..
        },
    ) = (old, new)
    {
        *slot = Some(link.clone());
    }
}

/// Emphasis starts are absolute on the slide timeline, so moving an object or group moves them
/// by the same amount. Saturating; an emphasis never lands before the new start.
pub(super) fn shift_emphasis_slice(
    emphasis: &mut [coursecraft_course::Emphasis],
    old_start: u32,
    new_start: u32,
) {
    if new_start == old_start {
        return;
    }
    for e in emphasis {
        let moved = if new_start > old_start {
            e.start_ms.saturating_add(new_start - old_start)
        } else {
            e.start_ms.saturating_sub(old_start - new_start)
        };
        e.start_ms = moved.max(new_start);
    }
}

/// Move everything on `obj` that is timed from its start: its emphasis, and the motion paths on
/// the object's timeline. Paths on the slide's timeline stay. Call it before the start changes.
pub(super) fn shift_effects_with_start(obj: &mut Object, new_start: u32) {
    let old_start = obj.timing.start_ms;
    shift_emphasis_slice(&mut obj.emphasis, old_start, new_start);
    for path in &mut obj.motion_paths {
        if path.clock != coursecraft_course::MotionPathClock::Object {
            continue;
        }
        if let Some(start) = &mut path.start_ms {
            *start = if new_start >= old_start {
                start
                    .saturating_add(new_start - old_start)
                    .min(coursecraft_course::MAX_TIMELINE_DURATION_MS)
            } else {
                start.saturating_sub(old_start - new_start)
            };
        }
    }
}

/// One group's emphasis-anchor: its minimum member start before a timing
/// change, captured so the group's own emphasis can follow the move.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct GroupEmphasisAnchor {
    group_id: String,
    owner: Option<String>,
    old_min_ms: u32,
}

/// Capture emphasis anchors for every distinct group (with emphasis) that
/// any of `object_ids` belongs to, before their timings change.
pub(super) fn group_emphasis_anchors(
    slide: &Slide,
    object_ids: &[String],
) -> Vec<GroupEmphasisAnchor> {
    let mut anchors: Vec<GroupEmphasisAnchor> = Vec::new();
    for oid in object_ids {
        let Some((group, owner)) = slide.group_of_object(oid) else {
            continue;
        };
        if group.emphasis.is_empty() {
            continue;
        }
        let owner_owned = owner.map(str::to_owned);
        if anchors
            .iter()
            .any(|a| a.group_id == group.id && a.owner == owner_owned)
        {
            continue;
        }
        if let Some(old_min) = slide.group_timing(&group.id, owner).map(|t| t.start_ms) {
            anchors.push(GroupEmphasisAnchor {
                group_id: group.id.clone(),
                owner: owner_owned,
                old_min_ms: old_min,
            });
        }
    }
    anchors
}

/// After a timing change, shift each anchored group's emphasis by however
/// much its minimum member start moved.
pub(super) fn shift_group_emphasis(
    slide: &mut Slide,
    anchors: &[GroupEmphasisAnchor],
) -> Result<()> {
    for anchor in anchors {
        let Some(new_min) = slide
            .group_timing(&anchor.group_id, anchor.owner.as_deref())
            .map(|t| t.start_ms)
        else {
            continue;
        };
        if new_min == anchor.old_min_ms {
            continue;
        }
        let groups = groups_vec_mut(slide, anchor.owner.as_deref())?;
        if let Some(group) = groups.iter_mut().find(|g| g.id == anchor.group_id) {
            shift_emphasis_slice(&mut group.emphasis, anchor.old_min_ms, new_min);
        }
    }
    Ok(())
}

pub(super) fn object_update(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.update";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let name: Option<String> = opt(C, p, "name")?;
    check_handle_input(C, p)?;
    let kind: Option<ObjectKind> = opt(C, p, "kind")?.map(|mut kind| {
        clamp_shape_adjust(&mut kind);
        normalize_slider_handle_size(&mut kind);
        kind
    });
    let timing: Option<Timing> = opt(C, p, "timing")?;
    let initial_state: Option<String> = opt(C, p, "initial_state")?;
    let decorative: Option<bool> = opt(C, p, "decorative")?;
    // Length of the file a changed `kind.src` points at, when known: used
    // only to report cue points past its end, as `object.set_media` does.
    let file_duration_ms = parse_file_ms(C, p)?;
    let map = obj(C, p)?;
    if let Some(k) = &kind {
        validate_kind_text(C, k)?;
        refuse_spotlight_on_master(C, s, &sid, k)?;
        refuse_main_language_track(C, &s.course, (&sid, &oid), k)?;
    }
    let placeholder_update = placeholder_update_for(C, s, &sid, &oid, &kind, map)?;

    let button_set = map
        .get("button_set")
        .map(|v| button_set_name(C, v).map(|name| (name, s.course.theme.clone())))
        .transpose()?;
    let follow_before = if kind.is_some() {
        super::slide::TitleFollowBefore::capture(&s.course, &sid)
    } else {
        None
    };
    let slide = slide_mut(s, &sid)?;
    let kind = match kind {
        Some(k) => Some(checked_spotlight_kind(C, slide, &oid, k)?),
        None => None,
    };
    let spotlight_kind = matches!(kind, Some(ObjectKind::Spotlight { .. }));
    let group_anchors = if timing.is_some() {
        group_emphasis_anchors(slide, std::slice::from_ref(&oid))
    } else {
        Vec::new()
    };
    let mut cleared_cuts = 0usize;
    let mut cleared_splits = 0usize;
    let mut kept_cues: Option<usize> = None;
    let mut cues_past_end: Option<usize> = None;
    let obj = find_object_mut(slide, &oid)?;
    if let Some(n) = name {
        obj.name = text(C, n, "name")?;
    }
    if let Some(mut k) = kind {
        keep_text_style_link(&obj.kind, &mut k, kind_omits_text_style(p));
        // A new media file cannot keep the cuts and split points that
        // belong to the old one.
        let old_src = match &obj.kind {
            ObjectKind::Audio { src, .. } | ObjectKind::Video { src, .. } => Some(src.clone()),
            _ => None,
        };
        let new_src = match &k {
            ObjectKind::Audio { src, .. } | ObjectKind::Video { src, .. } => Some(src.clone()),
            _ => None,
        };
        if let (Some(old_src), Some(new_src)) = (&old_src, &new_src)
            && old_src != new_src
        {
            let (cuts, splits) = match &obj.kind {
                ObjectKind::Audio { cuts, splits, .. } | ObjectKind::Video { cuts, splits, .. } => {
                    (cuts.len(), splits.len())
                }
                _ => (0, 0),
            };
            cleared_cuts = cuts;
            cleared_splits = splits;
            // Cue points stay with the replaced file (see
            // `object.set_media`); report how many were kept and, when
            // the new length is known, how many sit past its end.
            let replacement_cues: &[coursecraft_course::Cue] = match &k {
                ObjectKind::Video { cues, .. } => cues,
                _ => &[],
            };
            let (kept, past_end) = cue_replacement_counts(replacement_cues, file_duration_ms);
            kept_cues = Some(kept);
            cues_past_end = past_end;
            match &mut k {
                ObjectKind::Audio { cuts, splits, .. } | ObjectKind::Video { cuts, splits, .. } => {
                    cuts.clear();
                    splits.clear();
                }
                _ => {}
            }
        }
        let old_plain = obj
            .entrance
            .as_ref()
            .filter(|anim| anim.paragraph_starts_ms.is_some())
            .and_then(|_| obj.kind.paragraph_animation_text())
            .map(std::borrow::Cow::into_owned);
        obj.kind = k;
        if let Some(old_plain) = old_plain {
            super::text::align_object_paragraph_starts(obj, &old_plain);
        }
        super::text::sync_text_frame(obj);
    }
    if let Some(t) = timing {
        shift_effects_with_start(obj, t.start_ms);
        obj.timing = t;
    }
    if let Some(is) = initial_state {
        let is = text(C, is, "initial_state")?;
        if is.trim().is_empty() {
            return Err(bad(C, "initial_state is empty"));
        }
        obj.initial_state = is;
    }
    if let Some(v) = map.get("focus_order") {
        obj.focus_order = match v {
            Json::Null => None,
            Json::Number(n) => {
                let Some(value) = n.as_u64().filter(|n| *n <= u64::from(u32::MAX)) else {
                    return Err(bad(
                        C,
                        "`focus_order` must be an unsigned 32-bit integer or null",
                    ));
                };
                #[allow(clippy::cast_possible_truncation)]
                Some(value as u32)
            }
            _ => {
                return Err(bad(
                    C,
                    "`focus_order`: expected an unsigned integer or null",
                ));
            }
        };
    }
    if let Some(v) = map.get("phone") {
        obj.phone = phone_settings(C, v)?;
    }
    if let Some(v) = decorative {
        obj.decorative = v;
    }
    if let Some(ph) = placeholder_update {
        obj.placeholder = ph;
    }
    if let Some(v) = map.get("description") {
        obj.description = match v {
            Json::Null => None,
            Json::String(s) => {
                let s = text(C, s.clone(), "description")?;
                if s.trim().is_empty() { None } else { Some(s) }
            }
            _ => return Err(bad(C, "`description`: expected string or null")),
        };
    }
    if let Some((name, theme)) = button_set {
        apply_button_set(obj, &name, &theme);
    }
    shift_group_emphasis(slide, &group_anchors)?;
    if spotlight_kind {
        super::spotlight::sync_frames(slide);
    }
    if let Some(follow) = follow_before {
        follow.apply(&mut s.course, &sid, &oid);
    }
    clear_incompatible_place(&mut s.course, &sid, &oid);
    keep_valid(s, was_valid)?;
    if let Some(report) =
        media_replacement_report(cleared_cuts, cleared_splits, kept_cues, cues_past_end)
    {
        return Ok(report);
    }
    Ok(Json::Null)
}

/// The `phone` of `object.update`; nothing set is the same as null.
fn phone_settings(cmd: &str, value: &Json) -> Result<Option<coursecraft_course::PhoneObject>> {
    let phone: Option<coursecraft_course::PhoneObject> =
        serde_json::from_value(value.clone()).map_err(|e| bad(cmd, format!("`phone`: {e}")))?;
    if let Some(order) = phone.and_then(|phone| phone.order)
        && !(1..=coursecraft_course::MAX_PHONE_ORDER).contains(&order)
    {
        return Err(bad(
            cmd,
            format!(
                "`phone.order` must be 1 to {}",
                coursecraft_course::MAX_PHONE_ORDER
            ),
        ));
    }
    Ok(phone.filter(|phone| !phone.is_empty()))
}

/// If `oid` on `sid` names a `place` whose placeholder no longer matches `oid`'s current
/// `ObjectKind`, clear `place` (and `title_from_slide` if the slide lost its title source).
fn clear_incompatible_place(course: &mut coursecraft_course::Course, sid: &str, oid: &str) {
    if course.master(sid).is_some() {
        return;
    }
    let incompatible = course.slide(sid).is_some_and(|slide| {
        let Some(obj) = slide.objects.iter().find(|o| o.id == oid) else {
            return false;
        };
        let Some(place) = obj.place.as_deref() else {
            return false;
        };
        if place.is_empty() {
            return false;
        }
        let Some(master) = slide.master.as_deref() else {
            return true;
        };
        !course.design_places(master).iter().any(|ph| {
            ph.id == place
                && ph
                    .placeholder
                    .is_some_and(|kind| kind.matches_kind(&obj.kind))
        })
    });
    if incompatible
        && let Some(slide) = course.slide_mut(sid)
        && let Some(obj) = slide.objects.iter_mut().find(|o| o.id == oid)
    {
        obj.place = None;
    }
    let lost_title = course.play_slide(sid).is_some_and(|slide| {
        slide.title_from_slide == Some(true) && !course.slide_has_title_source(slide)
    });
    if lost_title && let Some(slide) = course.play_slide_mut(sid) {
        slide.title_from_slide = None;
    }
}

/// A spotlight kind given to `object.update` gets the checks `object.add` makes: opacity and
/// padding clamp, targets must be usable on the object's layer, and a standalone spotlight
/// needs a shape. Any other kind passes unchanged.
fn checked_spotlight_kind(
    cmd: &str,
    slide: &Slide,
    oid: &str,
    mut kind: ObjectKind,
) -> Result<ObjectKind> {
    let ObjectKind::Spotlight {
        targets,
        shape,
        opacity,
        padding,
        ..
    } = &mut kind
    else {
        return Ok(kind);
    };
    *opacity = super::spotlight::clamp_opacity(*opacity);
    *padding = super::spotlight::clamp_padding(*padding);
    if targets.is_empty() {
        if shape.is_none() {
            return Err(bad(cmd, "a spotlight without targets needs a `shape`"));
        }
    } else {
        let layer = slide
            .object(oid)
            .ok_or_else(|| {
                EngineError::NotFound(format!("object {oid:?} is not on slide {:?}", slide.id))
            })?
            .1
            .map(str::to_owned);
        *targets = super::spotlight::check_targets(cmd, slide, layer.as_deref(), targets)?;
    }
    Ok(kind)
}

/// One block of the phone column by the objects it holds.
type PhoneBlockKey = Vec<String>;

fn phone_block_key(block: &coursecraft_course::PhoneBlock) -> PhoneBlockKey {
    if block.objects.is_empty() {
        return vec![format!(
            "@question:{:?}",
            (
                block.frame.x.to_bits(),
                block.frame.y.to_bits(),
                block.frame.w.to_bits(),
                block.frame.h.to_bits()
            )
        )];
    }
    let mut key = block.objects.clone();
    key.sort();
    key
}

fn phone_locate(
    blocks: &[coursecraft_course::PhoneBlock],
    object: &str,
) -> Option<(Vec<usize>, PhoneBlockKey)> {
    for (index, block) in blocks.iter().enumerate() {
        if block.objects.iter().any(|id| id == object) {
            return Some((vec![index], phone_block_key(block)));
        }
        if let Some((mut path, key)) = phone_locate(&block.inner, object) {
            path.insert(0, index);
            return Some((path, key));
        }
    }
    None
}

fn phone_slice<'a>(
    plan: &'a coursecraft_course::PhonePlan,
    sheet: Option<&str>,
    parent: &[usize],
) -> Option<&'a [coursecraft_course::PhoneBlock]> {
    let mut blocks = match sheet {
        Some(layer) => {
            &plan
                .sheets
                .iter()
                .find(|sheet| sheet.layer == layer)?
                .blocks
        }
        None => &plan.blocks,
    };
    for &index in parent {
        blocks = &blocks.get(index)?.inner;
    }
    Some(blocks)
}

fn phone_subtree_ids(block: &coursecraft_course::PhoneBlock, out: &mut Vec<String>) {
    out.extend(block.objects.iter().cloned());
    for inner in &block.inner {
        phone_subtree_ids(inner, out);
    }
}

fn phone_effective_order(ids: &[String], order_of: &dyn Fn(&str) -> Option<u16>) -> Option<u16> {
    ids.iter().filter_map(|id| order_of(id)).min()
}

fn phone_simulate_orders(
    natural: &[PhoneBlockKey],
    orders: &std::collections::HashMap<PhoneBlockKey, Option<u16>>,
) -> Vec<PhoneBlockKey> {
    let mut placed: Vec<(u16, usize, &PhoneBlockKey)> = Vec::new();
    let mut out: Vec<PhoneBlockKey> = Vec::new();
    for (index, key) in natural.iter().enumerate() {
        match orders.get(key).copied().flatten() {
            Some(order) => placed.push((order, index, key)),
            None => out.push(key.clone()),
        }
    }
    placed.sort_by_key(|&(order, index, _)| (order, index));
    for (order, _, key) in placed {
        let at = usize::from(order).saturating_sub(1).min(out.len());
        out.insert(at, key.clone());
    }
    out
}

fn phone_order_changes(
    ids: &[String],
    selected: &str,
    old_order: &dyn Fn(&str) -> Option<u16>,
    new_effective: Option<u16>,
) -> Vec<(String, Option<u16>)> {
    if ids.is_empty() {
        return Vec::new();
    }
    let mut desired: Vec<(&str, Option<u16>)> =
        ids.iter().map(|id| (id.as_str(), old_order(id))).collect();
    if let Some(order) = new_effective {
        let primary = if ids.iter().any(|id| id == selected) {
            selected
        } else {
            ids.first().map(String::as_str).unwrap_or(selected)
        };
        for (id, value) in &mut desired {
            if *id == primary {
                *value = Some(order);
            } else if matches!(*value, Some(old) if old < order) {
                *value = None;
            }
        }
    } else {
        for (_, value) in &mut desired {
            *value = None;
        }
    }
    desired
        .into_iter()
        .filter(|&(id, value)| old_order(id) != value)
        .map(|(id, value)| (id.to_owned(), value))
        .collect()
}

fn phone_apply_order_changes(slide: &mut Slide, changes: &[(String, Option<u16>)]) -> bool {
    let mut applied = true;
    for (id, order) in changes {
        let object = slide
            .objects
            .iter_mut()
            .find(|object| &object.id == id)
            .or_else(|| {
                slide
                    .layers
                    .iter_mut()
                    .flat_map(|layer| layer.objects.iter_mut())
                    .find(|object| &object.id == id)
            });
        let Some(object) = object else {
            applied = false;
            continue;
        };
        let mut phone = object.phone.unwrap_or_default();
        phone.order = *order;
        object.phone = if phone.is_empty() { None } else { Some(phone) };
    }
    applied
}

/// The longest common subsequence of the block keys, in natural order.
fn phone_lcs(natural: &[PhoneBlockKey], target: &[PhoneBlockKey]) -> Vec<PhoneBlockKey> {
    let (n, m) = (natural.len(), target.len());
    let mut lengths = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lengths[i][j] = if natural[i] == target[j] {
                lengths[i + 1][j + 1] + 1
            } else {
                lengths[i + 1][j].max(lengths[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while i < n && j < m {
        if natural[i] == target[j] {
            out.push(natural[i].clone());
            i += 1;
            j += 1;
        } else if lengths[i + 1][j] >= lengths[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PhoneBlockSig {
    key: PhoneBlockKey,
    inner: Vec<PhoneBlockSig>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PhonePlanSig {
    blocks: Vec<PhoneBlockSig>,
    sheets: Vec<(String, Vec<PhoneBlockSig>)>,
}

fn phone_blocks_sig(blocks: &[coursecraft_course::PhoneBlock]) -> Vec<PhoneBlockSig> {
    blocks
        .iter()
        .map(|block| PhoneBlockSig {
            key: phone_block_key(block),
            inner: phone_blocks_sig(&block.inner),
        })
        .collect()
}

fn phone_plan_sig(plan: &coursecraft_course::PhonePlan) -> PhonePlanSig {
    PhonePlanSig {
        blocks: phone_blocks_sig(&plan.blocks),
        sheets: plan
            .sheets
            .iter()
            .map(|sheet| (sheet.layer.clone(), phone_blocks_sig(&sheet.blocks)))
            .collect(),
    }
}

fn phone_sig_slice_mut<'a>(
    sig: &'a mut PhonePlanSig,
    sheet: Option<&str>,
    parent: &[usize],
) -> Option<&'a mut Vec<PhoneBlockSig>> {
    let mut blocks = match sheet {
        Some(layer) => &mut sig.sheets.iter_mut().find(|(id, _)| id == layer)?.1,
        None => &mut sig.blocks,
    };
    for &index in parent {
        blocks = &mut blocks.get_mut(index)?.inner;
    }
    Some(blocks)
}

fn phone_group_prejoin_ranges(
    joined: &[coursecraft_course::PhoneBlock],
    prejoin: &[coursecraft_course::PhoneBlock],
) -> Option<Vec<std::ops::Range<usize>>> {
    let mut ranges = Vec::with_capacity(joined.len());
    let mut cursor = 0usize;
    for block in joined {
        let start = cursor;
        if block.objects.is_empty() {
            let pre = prejoin.get(cursor)?;
            if !pre.objects.is_empty() || phone_block_key(pre) != phone_block_key(block) {
                return None;
            }
            cursor += 1;
        } else {
            let mut collected: Vec<&str> = Vec::with_capacity(block.objects.len());
            while collected.len() < block.objects.len() {
                let pre = prejoin.get(cursor)?;
                if pre.objects.is_empty() {
                    return None;
                }
                collected.extend(pre.objects.iter().map(String::as_str));
                cursor += 1;
            }
            let expected: Vec<&str> = block.objects.iter().map(String::as_str).collect();
            if collected != expected {
                return None;
            }
        }
        ranges.push(start..cursor);
    }
    (cursor == prejoin.len()).then_some(ranges)
}

/// Longest prefix of `target` that appears as a subsequence of `natural`.
fn phone_natural_prefix_len(natural: &[PhoneBlockKey], target: &[PhoneBlockKey]) -> usize {
    let mut natural_index = 0usize;
    let mut prefix = 0usize;
    for key in target {
        let Some(offset) = natural
            .get(natural_index..)
            .and_then(|rest| rest.iter().position(|candidate| candidate == key))
        else {
            break;
        };
        natural_index += offset + 1;
        prefix += 1;
    }
    prefix
}

type PhoneChanges = Vec<(String, Option<u16>)>;

struct PhoneSolveCtx<'a> {
    course: &'a coursecraft_course::Course,
    slide: &'a Slide,
    layers: &'a [&'a str],
    oid: &'a str,
    pre_natural_keys: &'a [PhoneBlockKey],
    pre_current_keys: &'a [PhoneBlockKey],
    pre_target_keys: &'a [PhoneBlockKey],
    subtrees: &'a std::collections::HashMap<PhoneBlockKey, Vec<String>>,
    old_orders: &'a std::collections::HashMap<PhoneBlockKey, Option<u16>>,
    expected_sig: &'a PhonePlanSig,
    selected_range: std::ops::Range<usize>,
    neighbor_range: std::ops::Range<usize>,
    ancestor_min_order: usize,
}

impl PhoneSolveCtx<'_> {
    fn order_of(&self, id: &str) -> Option<u16> {
        self.slide
            .object(id)
            .and_then(|(object, _)| object.phone)
            .and_then(|phone| phone.order)
    }

    fn verify(&self, changes: &PhoneChanges) -> bool {
        if changes.is_empty() {
            return false;
        }
        let mut probe = self.slide.clone();
        if !phone_apply_order_changes(&mut probe, changes) {
            return false;
        }
        let probed = coursecraft_course::phone_plan_at_rest(self.course, &probe, self.layers);
        phone_plan_sig(&probed) == *self.expected_sig
    }

    fn collect_changes(
        &self,
        orders: &std::collections::HashMap<PhoneBlockKey, Option<u16>>,
    ) -> PhoneChanges {
        let mut changes = Vec::new();
        for key in self.pre_natural_keys {
            let new_effective = orders.get(key).copied().flatten();
            if self.old_orders.get(key) == Some(&new_effective) {
                continue;
            }
            if let Some(ids) = self.subtrees.get(key) {
                changes.extend(phone_order_changes(
                    ids,
                    self.oid,
                    &|id| self.order_of(id),
                    new_effective,
                ));
            }
        }
        changes
    }

    fn try_orders(
        &self,
        orders: &std::collections::HashMap<PhoneBlockKey, Option<u16>>,
    ) -> Option<PhoneChanges> {
        if phone_simulate_orders(self.pre_natural_keys, orders) != self.pre_target_keys {
            return None;
        }
        let changes = self.collect_changes(orders);
        (!changes.is_empty() && self.verify(&changes)).then_some(changes)
    }

    fn best_single_in(
        &self,
        indices: impl Iterator<Item = usize>,
        candidates: &[Option<u16>],
    ) -> Option<PhoneChanges> {
        let mut best: Option<(usize, PhoneChanges)> = None;
        for index in indices {
            let Some(key) = self.pre_current_keys.get(index) else {
                continue;
            };
            for &value in candidates {
                let mut orders = self.old_orders.clone();
                orders.insert(key.clone(), value);
                if let Some(changes) = self.try_orders(&orders) {
                    let cost = changes.len();
                    if best.as_ref().is_none_or(|(known, _)| cost < *known) {
                        best = Some((cost, changes));
                    }
                }
            }
        }
        best.map(|(_, changes)| changes)
    }

    fn try_lcs_fallback(&self) -> Option<PhoneChanges> {
        let keeping = phone_lcs(self.pre_natural_keys, self.pre_target_keys);
        let mut orders = self.old_orders.clone();
        for (index, key) in self.pre_target_keys.iter().enumerate() {
            if keeping.contains(key) {
                orders.insert(key.clone(), None);
            } else {
                let order = u16::try_from(index.saturating_add(1))
                    .ok()
                    .filter(|order| *order <= coursecraft_course::MAX_PHONE_ORDER)?;
                orders.insert(key.clone(), Some(order));
            }
        }
        self.try_orders(&orders)
    }

    fn try_card_prefix_fallback(&self) -> Option<PhoneChanges> {
        if self.ancestor_min_order == 0 {
            return None;
        }
        let prefix = phone_natural_prefix_len(self.pre_natural_keys, self.pre_target_keys);
        let base = self.ancestor_min_order.max(prefix.saturating_add(1));
        let mut orders = self.old_orders.clone();
        for (index, key) in self.pre_target_keys.iter().enumerate() {
            if index < prefix {
                orders.insert(key.clone(), None);
            } else {
                let offset = index.saturating_sub(prefix);
                let order = u16::try_from(base.saturating_add(offset))
                    .ok()
                    .filter(|order| *order <= coursecraft_course::MAX_PHONE_ORDER)?;
                orders.insert(key.clone(), Some(order));
            }
        }
        self.try_orders(&orders)
    }

    fn solve(&self) -> Option<PhoneChanges> {
        let max_order = self
            .pre_current_keys
            .len()
            .max(self.ancestor_min_order.saturating_add(1))
            .min(usize::from(coursecraft_course::MAX_PHONE_ORDER));
        let candidates: Vec<Option<u16>> = std::iter::once(None)
            .chain((1..=max_order).filter_map(|value| u16::try_from(value).ok().map(Some)))
            .collect();
        self.best_single_in(self.selected_range.clone(), &candidates)
            .or_else(|| self.best_single_in(self.neighbor_range.clone(), &candidates))
            .or_else(|| {
                self.best_single_in(
                    (0..self.pre_current_keys.len()).filter(|index| {
                        !self.selected_range.contains(index) && !self.neighbor_range.contains(index)
                    }),
                    &candidates,
                )
            })
            .or_else(|| self.try_lcs_fallback())
            .or_else(|| self.try_card_prefix_fallback())
    }
}

pub(super) fn object_phone_move(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.phone_move";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let direction: String = req(C, p, "direction")?;
    if direction != "up" && direction != "down" {
        return Err(bad(C, "`direction` must be \"up\" or \"down\""));
    }
    let layer: Option<String> = opt(C, p, "layer")?;
    if s.course.master(&sid).is_some()
        || s.course.is_feedback_layouts(&sid)
        || s.course.component(&sid).is_some()
    {
        return Err(bad(C, "only slides have a phone column"));
    }
    let slide = s
        .course
        .slide(&sid)
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} not found")))?;
    if slide.draw.is_some() {
        return Err(bad(C, "a draw slide has no phone column of its own"));
    }
    if let Some(layer) = layer.as_deref()
        && slide.layer(layer).is_none()
    {
        return Err(EngineError::NotFound(format!(
            "layer {layer:?} is not on slide {sid:?}"
        )));
    }
    if slide.object(&oid).is_none() {
        return Err(EngineError::NotFound(format!(
            "object {oid:?} is not on slide {sid:?}"
        )));
    }
    let layers: Vec<&str> = layer.iter().map(String::as_str).collect();
    let current = coursecraft_course::phone_plan_at_rest(&s.course, slide, &layers);
    let pre_current = coursecraft_course::phone_plan_prejoin_at_rest(&s.course, slide, &layers);
    let pre_natural =
        coursecraft_course::phone_plan_prejoin_natural_at_rest(&s.course, slide, &layers);
    let locate = |plan: &coursecraft_course::PhonePlan, object: &str| {
        if let Some((path, key)) = phone_locate(&plan.blocks, object) {
            Some((None, path, key))
        } else {
            plan.sheets.iter().find_map(|sheet| {
                phone_locate(&sheet.blocks, object)
                    .map(|(path, key)| (Some(sheet.layer.clone()), path, key))
            })
        }
    };
    let (sheet, current_path, selected_key) =
        locate(&current, &oid).ok_or_else(|| bad(C, "the object is not in the phone column"))?;
    let (pre_sheet, pre_current_path, _) = locate(&pre_current, &oid)
        .ok_or_else(|| bad(C, "the object is not in the phone column"))?;
    let (nat_sheet, pre_natural_path, _) = locate(&pre_natural, &oid)
        .ok_or_else(|| bad(C, "the object is not in the phone column"))?;
    if pre_sheet != sheet || nat_sheet != sheet {
        return Err(bad(C, "the object's phone blocks cannot be ordered here"));
    }
    let current_parent = current_path
        .split_last()
        .map(|(_, parent)| parent)
        .unwrap_or(&[]);
    let pre_current_parent = pre_current_path
        .split_last()
        .map(|(_, parent)| parent)
        .unwrap_or(&[]);
    let pre_natural_parent = pre_natural_path
        .split_last()
        .map(|(_, parent)| parent)
        .unwrap_or(&[]);
    let current_siblings = phone_slice(&current, sheet.as_deref(), current_parent)
        .ok_or_else(|| bad(C, "the object's phone block is missing"))?;
    let pre_current_siblings = phone_slice(&pre_current, sheet.as_deref(), pre_current_parent)
        .ok_or_else(|| bad(C, "the object's phone block is missing"))?;
    let pre_natural_siblings = phone_slice(&pre_natural, sheet.as_deref(), pre_natural_parent)
        .ok_or_else(|| bad(C, "the object's phone block is missing"))?;

    let current_keys: Vec<PhoneBlockKey> = current_siblings.iter().map(phone_block_key).collect();
    let selected_at = current_keys
        .iter()
        .position(|key| key == &selected_key)
        .ok_or_else(|| bad(C, "the object is not in the phone column"))?;
    let neighbor_at = match direction.as_str() {
        "up" if selected_at > 0 => selected_at - 1,
        "up" => {
            return Err(bad(
                C,
                "the object's block is already at the top of the column",
            ));
        }
        "down" if selected_at + 1 < current_keys.len() => selected_at + 1,
        _ => {
            return Err(bad(
                C,
                "the object's block is already at the bottom of the column",
            ));
        }
    };

    let ranges = phone_group_prejoin_ranges(current_siblings, pre_current_siblings)
        .ok_or_else(|| bad(C, "the object's phone blocks cannot be ordered here"))?;
    let pre_current_keys: Vec<PhoneBlockKey> =
        pre_current_siblings.iter().map(phone_block_key).collect();
    let pre_natural_keys: Vec<PhoneBlockKey> =
        pre_natural_siblings.iter().map(phone_block_key).collect();
    let mut sorted_current = pre_current_keys.clone();
    let mut sorted_natural = pre_natural_keys.clone();
    sorted_current.sort();
    sorted_natural.sort();
    if sorted_current != sorted_natural {
        return Err(bad(C, "the object's phone blocks cannot be ordered here"));
    }

    let lo = selected_at.min(neighbor_at);
    let hi = selected_at.max(neighbor_at);
    let lo_range = ranges
        .get(lo)
        .cloned()
        .ok_or_else(|| bad(C, "the object's phone blocks cannot be ordered here"))?;
    let hi_range = ranges
        .get(hi)
        .cloned()
        .ok_or_else(|| bad(C, "the object's phone blocks cannot be ordered here"))?;
    let selected_range = ranges
        .get(selected_at)
        .cloned()
        .ok_or_else(|| bad(C, "the object's phone blocks cannot be ordered here"))?;
    let neighbor_range = ranges
        .get(neighbor_at)
        .cloned()
        .ok_or_else(|| bad(C, "the object's phone blocks cannot be ordered here"))?;
    let mut pre_target_keys: Vec<PhoneBlockKey> = Vec::with_capacity(pre_current_keys.len());
    pre_target_keys.extend_from_slice(&pre_current_keys[..lo_range.start]);
    pre_target_keys.extend_from_slice(&pre_current_keys[hi_range.clone()]);
    pre_target_keys.extend_from_slice(&pre_current_keys[lo_range]);
    pre_target_keys.extend_from_slice(&pre_current_keys[hi_range.end..]);

    let mut expected_sig = phone_plan_sig(&current);
    if let Some(target_slice) =
        phone_sig_slice_mut(&mut expected_sig, sheet.as_deref(), current_parent)
    {
        target_slice.swap(selected_at, neighbor_at);
    }

    let mut subtrees: std::collections::HashMap<PhoneBlockKey, Vec<String>> =
        std::collections::HashMap::new();
    for (block, key) in pre_current_siblings.iter().zip(&pre_current_keys) {
        let mut ids = Vec::new();
        phone_subtree_ids(block, &mut ids);
        subtrees.insert(key.clone(), ids);
    }
    let order_of = |id: &str| {
        slide
            .object(id)
            .and_then(|(object, _)| object.phone)
            .and_then(|phone| phone.order)
    };
    let mut old_orders: std::collections::HashMap<PhoneBlockKey, Option<u16>> =
        std::collections::HashMap::new();
    for key in &pre_current_keys {
        let ids = subtrees.get(key).map(Vec::as_slice).unwrap_or(&[]);
        old_orders.insert(key.clone(), phone_effective_order(ids, &order_of));
    }
    if phone_simulate_orders(&pre_natural_keys, &old_orders) != pre_current_keys {
        return Err(bad(C, "the object's phone blocks cannot be ordered here"));
    }

    let ancestor_min_order = pre_current_parent
        .iter()
        .map(|&index| index.saturating_add(1))
        .max()
        .unwrap_or(0);
    let solver = PhoneSolveCtx {
        course: &s.course,
        slide,
        layers: &layers,
        oid: &oid,
        pre_natural_keys: &pre_natural_keys,
        pre_current_keys: &pre_current_keys,
        pre_target_keys: &pre_target_keys,
        subtrees: &subtrees,
        old_orders: &old_orders,
        expected_sig: &expected_sig,
        selected_range,
        neighbor_range,
        ancestor_min_order,
    };
    let changes = solver
        .solve()
        .ok_or_else(|| bad(C, "the object's block cannot be moved on phones"))?;

    let slide = slide_mut(s, &sid)?;
    phone_apply_order_changes(slide, &changes);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn object_reorder(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.reorder";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let index: usize = req(C, p, "index")?;

    let slide = slide_mut(s, &sid)?;
    let sid_str = slide.id.clone();
    if let Some(pos) = slide.objects.iter().position(|o| o.id == oid) {
        let obj = slide.objects.remove(pos);
        let at = index.min(slide.objects.len());
        slide.objects.insert(at, obj);
    } else {
        let mut found = false;
        for layer in &mut slide.layers {
            if let Some(pos) = layer.objects.iter().position(|o| o.id == oid) {
                let obj = layer.objects.remove(pos);
                let at = index.min(layer.objects.len());
                layer.objects.insert(at, obj);
                found = true;
                break;
            }
        }
        if !found {
            return Err(EngineError::NotFound(format!(
                "object {oid:?} is not on slide {sid_str:?}"
            )));
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// Read and deduplicate an `objects` id list, rejecting an empty list.
pub(super) fn objects_param(c: &str, p: &Json) -> Result<Vec<String>> {
    let objects: Vec<String> = req(c, p, "objects")?;
    let mut unique: Vec<String> = Vec::new();
    for id in objects {
        if !unique.contains(&id) {
            unique.push(id);
        }
    }
    if unique.is_empty() {
        return Err(bad(c, "`objects` is empty"));
    }
    Ok(unique)
}

fn finite_rect(rect: Rect) -> bool {
    [rect.x, rect.y, rect.w, rect.h]
        .iter()
        .all(|value| value.is_finite())
}

pub(super) fn frame_bbox(rects: impl Iterator<Item = Rect>) -> Option<Rect> {
    let mut iter = rects;
    let first = iter.next()?;
    let (mut left, mut top) = (first.x, first.y);
    let (mut right, mut bottom) = (first.x + first.w, first.y + first.h);
    for rect in iter {
        left = left.min(rect.x);
        top = top.min(rect.y);
        right = right.max(rect.x + rect.w);
        bottom = bottom.max(rect.y + rect.h);
    }
    Some(Rect {
        x: left,
        y: top,
        w: right - left,
        h: bottom - top,
    })
}

/// One rigid unit for align and distribute: an ungrouped object, or every
/// listed member of the same group. Its bounding box is what moves.
struct LayoutUnit {
    members: Vec<(String, Rect)>,
    bbox: Rect,
}

fn layout_units(entries: Vec<(String, Rect, Option<String>)>) -> Vec<LayoutUnit> {
    type GroupedUnit = (Option<String>, Vec<(String, Rect)>);
    let mut grouped: Vec<GroupedUnit> = Vec::new();
    for (id, frame, group) in entries {
        if let Some(ref group) = group
            && let Some(unit) = grouped
                .iter_mut()
                .find(|(key, _)| key.as_deref() == Some(group.as_str()))
        {
            unit.1.push((id, frame));
            continue;
        }
        grouped.push((group, vec![(id, frame)]));
    }
    grouped
        .into_iter()
        .filter_map(|(_, members)| {
            let bbox = frame_bbox(members.iter().map(|(_, rect)| *rect))?;
            Some(LayoutUnit { members, bbox })
        })
        .collect()
}

pub(super) fn object_align(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.align";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let objects = objects_param(C, p)?;
    let edge: String = req(C, p, "edge")?;
    let to: Option<String> = opt(C, p, "to")?;
    let to = to.as_deref().unwrap_or("selection");
    if !matches!(
        edge.as_str(),
        "left" | "center" | "right" | "top" | "middle" | "bottom"
    ) {
        return Err(bad(
            C,
            "`edge` must be left, center, right, top, middle or bottom",
        ));
    }
    if !matches!(to, "selection" | "slide") {
        return Err(bad(C, "`to` must be selection or slide"));
    }

    let slide_size = s.course.slide_size;
    let (units, slide_rect) = {
        let slide = s
            .course
            .slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        let mut entries: Vec<(String, Rect, Option<String>)> = Vec::new();
        for id in &objects {
            let (object, _) = slide.object(id).ok_or_else(|| {
                EngineError::NotFound(format!("object {id:?} is not on slide {sid:?}"))
            })?;
            if finite_rect(object.frame) {
                entries.push((id.clone(), object.frame, object.group.clone()));
            }
        }
        let slide_rect = Rect {
            x: 0.0,
            y: 0.0,
            w: slide_size.w as f32,
            h: slide_size.h as f32,
        };
        (layout_units(entries), slide_rect)
    };
    if units.is_empty() {
        return Ok(json!({ "moved": 0 }));
    }
    let reference = if to == "slide" || units.len() == 1 {
        slide_rect
    } else {
        frame_bbox(units.iter().map(|unit| unit.bbox)).unwrap_or(slide_rect)
    };

    let mut updates: Vec<(String, Rect)> = Vec::new();
    for unit in &units {
        let bbox = unit.bbox;
        let (dx, dy) = match edge.as_str() {
            "left" => (reference.x - bbox.x, 0.0),
            "center" => (reference.x + reference.w * 0.5 - bbox.w * 0.5 - bbox.x, 0.0),
            "right" => (reference.x + reference.w - bbox.w - bbox.x, 0.0),
            "top" => (0.0, reference.y - bbox.y),
            "middle" => (0.0, reference.y + reference.h * 0.5 - bbox.h * 0.5 - bbox.y),
            "bottom" => (0.0, reference.y + reference.h - bbox.h - bbox.y),
            _ => (0.0, 0.0),
        };
        if !dx.is_finite() || !dy.is_finite() {
            continue;
        }
        for (id, frame) in &unit.members {
            let mut next = *frame;
            next.x += dx;
            next.y += dy;
            if finite_rect(next) && next != *frame {
                updates.push((id.clone(), next));
            }
        }
    }
    let moved = updates.len();
    if moved > 0 {
        let slide = slide_mut(s, &sid)?;
        for (id, frame) in updates {
            find_object_mut(slide, &id)?.set_frame_moving_states(frame);
        }
        super::spotlight::sync_frames(slide);
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "moved": moved }))
}

pub(super) fn object_distribute(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.distribute";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let objects = objects_param(C, p)?;
    let axis: String = req(C, p, "axis")?;
    if !matches!(axis.as_str(), "horizontal" | "vertical") {
        return Err(bad(C, "`axis` must be horizontal or vertical"));
    }

    let units: Vec<(usize, LayoutUnit)> = {
        let slide = s
            .course
            .slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        let mut entries = Vec::new();
        for id in &objects {
            let (object, _) = slide.object(id).ok_or_else(|| {
                EngineError::NotFound(format!("object {id:?} is not on slide {sid:?}"))
            })?;
            if finite_rect(object.frame) {
                entries.push((id.clone(), object.frame, object.group.clone()));
            }
        }
        layout_units(entries).into_iter().enumerate().collect()
    };
    if units.len() < 3 {
        return Err(bad(C, "distribute needs at least 3 objects"));
    }

    let horizontal = axis == "horizontal";
    let mut sorted = units;
    sorted.sort_by(|a, b| {
        let (a_pos, b_pos) = if horizontal {
            (a.1.bbox.x, b.1.bbox.x)
        } else {
            (a.1.bbox.y, b.1.bbox.y)
        };
        a_pos.total_cmp(&b_pos).then(a.0.cmp(&b.0))
    });

    let Some((_, first)) = sorted.first() else {
        return Ok(json!({ "moved": 0 }));
    };
    let Some((_, last)) = sorted.last() else {
        return Ok(json!({ "moved": 0 }));
    };
    let (first_pos, first_size) = if horizontal {
        (first.bbox.x, first.bbox.w)
    } else {
        (first.bbox.y, first.bbox.h)
    };
    let (last_pos, last_size) = if horizontal {
        (last.bbox.x, last.bbox.w)
    } else {
        (last.bbox.y, last.bbox.h)
    };
    let total_span = (last_pos + last_size) - first_pos;
    let sum_sizes: f32 = sorted
        .iter()
        .map(|(_, unit)| if horizontal { unit.bbox.w } else { unit.bbox.h })
        .sum();
    #[allow(clippy::cast_precision_loss)]
    let gap = (total_span - sum_sizes) / (sorted.len() as f32 - 1.0);
    if !gap.is_finite() {
        return Ok(json!({ "moved": 0 }));
    }

    let mut updates: Vec<(String, Rect)> = Vec::new();
    let mut cursor = first_pos + first_size;
    let middle_end = sorted.len().saturating_sub(1);
    for (_, unit) in sorted.iter().take(middle_end).skip(1) {
        let target = cursor + gap;
        let delta = if horizontal {
            target - unit.bbox.x
        } else {
            target - unit.bbox.y
        };
        if !delta.is_finite() {
            continue;
        }
        for (id, frame) in &unit.members {
            let mut next = *frame;
            if horizontal {
                next.x += delta;
            } else {
                next.y += delta;
            }
            if finite_rect(next) && next != *frame {
                updates.push((id.clone(), next));
            }
        }
        cursor = target + if horizontal { unit.bbox.w } else { unit.bbox.h };
    }
    let moved = updates.len();
    if moved > 0 {
        let slide = slide_mut(s, &sid)?;
        for (id, frame) in updates {
            find_object_mut(slide, &id)?.set_frame_moving_states(frame);
        }
        super::spotlight::sync_frames(slide);
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "moved": moved }))
}

pub(super) fn object_match_size(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.match_size";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let objects = objects_param(C, p)?;
    let dimension: String = req(C, p, "dimension")?;
    if !matches!(dimension.as_str(), "width" | "height" | "both") {
        return Err(bad(C, "`dimension` must be width, height or both"));
    }

    let entries: Vec<(String, Rect)> = {
        let slide = s
            .course
            .slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        let mut entries = Vec::new();
        for id in &objects {
            let (object, _) = slide.object(id).ok_or_else(|| {
                EngineError::NotFound(format!("object {id:?} is not on slide {sid:?}"))
            })?;
            if finite_rect(object.frame) {
                entries.push((id.clone(), object.frame));
            }
        }
        entries
    };
    let Some((_, primary)) = entries.first() else {
        return Ok(json!({ "moved": 0 }));
    };
    let (width, height) = (primary.w, primary.h);

    let mut updates: Vec<(String, Rect)> = Vec::new();
    for (id, frame) in entries.iter().skip(1) {
        let mut next = *frame;
        if matches!(dimension.as_str(), "width" | "both") {
            next.w = width;
        }
        if matches!(dimension.as_str(), "height" | "both") {
            next.h = height;
        }
        if finite_rect(next) && next != *frame {
            updates.push((id.clone(), next));
        }
    }
    let moved = updates.len();
    if moved > 0 {
        let slide = slide_mut(s, &sid)?;
        for (id, frame) in updates {
            find_object_mut(slide, &id)?.set_frame_moving_states(frame);
        }
        super::spotlight::sync_frames(slide);
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "moved": moved }))
}

pub(super) fn layer_objects_ref<'a>(slide: &'a Slide, layer: Option<&str>) -> Result<&'a [Object]> {
    match layer {
        Some(lid) => slide
            .layer(lid)
            .map(|layer| layer.objects.as_slice())
            .ok_or_else(|| {
                EngineError::NotFound(format!("layer {lid:?} is not on slide {:?}", slide.id))
            }),
        None => Ok(slide.objects.as_slice()),
    }
}

fn objects_vec_mut<'a>(slide: &'a mut Slide, layer: Option<&str>) -> Result<&'a mut Vec<Object>> {
    match layer {
        Some(lid) => Ok(&mut layer_mut(slide, lid)?.objects),
        None => Ok(&mut slide.objects),
    }
}

fn groups_vec_mut<'a>(slide: &'a mut Slide, layer: Option<&str>) -> Result<&'a mut Vec<Group>> {
    match layer {
        Some(lid) => Ok(&mut layer_mut(slide, lid)?.groups),
        None => Ok(&mut slide.groups),
    }
}

pub(super) fn all_group_ids(slide: &Slide) -> Vec<String> {
    slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
        .filter_map(|object| object.group.clone())
        .collect()
}

pub(super) fn all_former_group_ids(slide: &Slide) -> Vec<String> {
    slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
        .filter_map(|object| object.former_group.clone())
        .collect()
}

/// A plain group of one is no group: clear the id from a lone remaining member. A group with
/// a record (an interactive group, which triggers may target) keeps its member. Returns each
/// dissolved group id with its surviving member, so spotlights can follow the survivor.
fn dissolve_single_member_groups(
    objects: &mut [Object],
    records: &[Group],
    copies: &[ComponentCopy],
) -> Vec<(String, String)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for g in objects.iter().filter_map(|o| o.group.as_ref()) {
        let n = counts.entry(g.clone()).or_insert(0);
        *n = n.saturating_add(1);
    }
    let mut dissolved = Vec::new();
    for o in objects.iter_mut() {
        let lone = |g: &String| {
            counts.get(g) == Some(&1)
                && !records.iter().any(|r| &r.id == g)
                && !copies.iter().any(|c| &c.group == g)
        };
        if let Some(group) = o.group.take_if(|g| lone(g)) {
            dissolved.push((group, o.id.clone()));
        }
    }
    dissolved
}

/// Remove any [`Group`] records on `slide` (base or layers) that have zero
/// member objects remaining on their owning layer. Returns the removed group
/// IDs so callers can clean up dangling triggers in the same undo step.
pub(super) fn remove_empty_group_records(slide: &mut Slide) -> Vec<String> {
    let mut dissolved =
        dissolve_single_member_groups(&mut slide.objects, &slide.groups, &slide.component_copies);
    for layer in &mut slide.layers {
        dissolved.extend(dissolve_single_member_groups(
            &mut layer.objects,
            &layer.groups,
            &slide.component_copies,
        ));
    }
    if !dissolved.is_empty() {
        // A spotlight that followed a dissolved group follows its last member.
        super::spotlight::rewrite_targets(slide, None, &|target| {
            dissolved
                .iter()
                .find(|(group, _)| group == target)
                .map(|(_, survivor)| vec![survivor.clone()])
        });
        super::spotlight::sync_frames(slide);
    }
    let mut removed = Vec::new();
    let base_objects = &slide.objects;
    slide.groups.retain(|g| {
        let has_member = base_objects
            .iter()
            .any(|o| o.group.as_deref() == Some(g.id.as_str()));
        if !has_member {
            removed.push(g.id.clone());
        }
        has_member
    });
    for layer in &mut slide.layers {
        let layer_objects = &layer.objects;
        layer.groups.retain(|g| {
            let has_member = layer_objects
                .iter()
                .any(|o| o.group.as_deref() == Some(g.id.as_str()));
            if !has_member {
                removed.push(g.id.clone());
            }
            has_member
        });
    }
    removed
}

fn cleanup_empty_groups_and_triggers(s: &mut Session, sid: &str) -> Result<usize> {
    let removed_groups = {
        let slide = slide_mut(s, sid)?;
        let removed = remove_empty_group_records(slide);
        if let Some(question) = slide.question.as_mut() {
            question
                .object_feedback
                .retain(|entry| !removed.contains(&entry.object));
        }
        slide.drop_lock_conditions(|_, condition| {
            removed
                .iter()
                .any(|group| condition_references_target(condition, group))
        });
        removed
    };
    if removed_groups.is_empty() {
        return Ok(0);
    }
    let mut needles = Vec::with_capacity(removed_groups.len().saturating_mul(3));
    for gid in &removed_groups {
        needles.push(format!("object {gid:?} is not on slide"));
        needles.push(format!("target {gid:?} is not on slide"));
        needles.push(format!("group {gid:?} on slide"));
    }
    Ok(remove_dangling_triggers(s, sid, &needles))
}

fn event_references_target(event: &Event, target_id: &str) -> bool {
    match event {
        Event::Click { object }
        | Event::DoubleClick { object }
        | Event::ClickOutside { object }
        | Event::HoverStart { object, .. }
        | Event::HoverEnd { object }
        | Event::StateChanges { object, .. }
        | Event::MediaEnds { object }
        | Event::CueReached { object, .. }
        | Event::AnimationCompletes { object, .. }
        | Event::MarkerOpened { object }
        | Event::FocusGained { object }
        | Event::FocusLost { object }
        | Event::MediaStarts { object }
        | Event::MediaPauses { object }
        | Event::MediaReaches { object, .. }
        | Event::RightClick { object }
        | Event::SliderReleased { object }
        | Event::MarkerClosed { object } => object == target_id,
        Event::KeyPressed { object, .. } => object.as_deref() == Some(target_id),
        Event::DroppedOn { object, target } => object == target_id || target == target_id,
        Event::ObjectsIntersect { a, b } | Event::ObjectsStopIntersecting { a, b } => {
            a == target_id || b == target_id
        }
        Event::TimerEnds { timer } => timer == target_id,
        Event::VariableChanges { variable } => {
            coursecraft_course::timer_id_for_remaining_variable(variable) == Some(target_id)
        }
        Event::TimelineStarts { .. }
        | Event::TimelineEnds { .. }
        | Event::TimelineReaches { .. }
        | Event::Submit
        | Event::SlideLeft
        | Event::PlayerButtonPressed { .. }
        | Event::LayerShown { .. }
        | Event::LayerHidden { .. }
        | Event::ChoiceSelected { .. } => false,
    }
}

fn action_references_target(action: &Action, target_id: &str) -> bool {
    match action {
        Action::ChangeState { object, .. }
        | Action::PlayMedia { object }
        | Action::PauseMedia { object }
        | Action::ToggleMedia { object }
        | Action::StopMedia { object }
        | Action::MoveOnPath { object, .. }
        | Action::MoveToStart { object, .. }
        | Action::Emphasize { object, .. }
        | Action::SetFocus { object } => object == target_id,
        Action::StartTimer { timer }
        | Action::PauseTimer { timer }
        | Action::ResetTimer { timer } => timer == target_id,
        Action::JumpToSlide { .. }
        | Action::ShowLayer { .. }
        | Action::HideLayer { .. }
        | Action::SetVariable { .. }
        | Action::PauseTimeline { .. }
        | Action::ResumeTimeline { .. }
        | Action::SeekTimeline { .. }
        | Action::StopAllMedia
        | Action::ResetObjectStates
        | Action::SubmitQuestion
        | Action::SubmitResults
        | Action::RetryQuiz
        | Action::ReviewQuiz
        | Action::ExitReview
        | Action::PrintSlide
        | Action::PrintResults
        | Action::CompleteCourse { .. }
        | Action::ExitCourse
        | Action::RestartCourse { .. }
        | Action::OpenUrl { .. }
        | Action::OpenFile { .. }
        | Action::RunJavaScript { .. }
        | Action::LightboxSlide { .. }
        | Action::CloseLightbox => false,
    }
}

pub(super) fn condition_references_target(condition: &Condition, target_id: &str) -> bool {
    match condition {
        Condition::All(list) | Condition::Any(list) => list
            .iter()
            .any(|inner| condition_references_target(inner, target_id)),
        Condition::Not(inner) => condition_references_target(inner, target_id),
        Condition::ObjectState { object, .. } | Condition::ObjectVisited { object, .. } => {
            object == target_id
        }
        Condition::Compare {
            variable, value, ..
        } => [Some(variable.as_str()), value.as_variable()]
            .into_iter()
            .flatten()
            .any(|name| {
                coursecraft_course::timer_id_for_remaining_variable(name) == Some(target_id)
            }),
    }
}

/// Every object or timer a trigger names in its event, action, or condition
/// (including `Timer.<id>.Remaining` variable references).
pub(super) fn trigger_references_target(trigger: &Trigger, target_id: &str) -> bool {
    event_references_target(&trigger.when, target_id)
        || action_references_target(&trigger.action, target_id)
        || trigger
            .condition
            .as_ref()
            .is_some_and(|c| condition_references_target(c, target_id))
}

fn derive_group_name(members: &[&Object]) -> String {
    const MAX_NAME_CHARS: usize = 48;
    for member in members {
        let raw = match &member.kind {
            ObjectKind::Text { text, .. } => Some(text.as_str()),
            ObjectKind::Button { label, .. } => Some(label.as_str()),
            _ => None,
        };
        if let Some(raw) = raw {
            let cleaned = raw.split_whitespace().collect::<Vec<_>>().join(" ");
            if !cleaned.is_empty() {
                return cleaned.chars().take(MAX_NAME_CHARS).collect();
            }
        }
    }
    "Button group".to_owned()
}

fn members_have_state(members: &[&Object], state: &str) -> bool {
    matches!(state, "normal" | "hidden" | "disabled")
        || members
            .iter()
            .any(|m| m.states.iter().any(|s| s.name == state))
}

pub(super) fn object_group(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.group";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let objects = objects_param(C, p)?;
    if objects.len() < 2 {
        return Err(bad(C, "group needs at least 2 objects"));
    }

    let (layer, member_ids, insert_at, new_group, old_groups) = {
        let slide = s
            .course
            .slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        let mut layer: Option<String> = None;
        let mut groups = BTreeSet::new();
        for (index, id) in objects.iter().enumerate() {
            let (object, owner) = slide.object(id).ok_or_else(|| {
                EngineError::NotFound(format!("object {id:?} is not on slide {sid:?}"))
            })?;
            let owner = owner.map(str::to_owned);
            if index == 0 {
                layer = owner;
            } else if layer != owner {
                return Err(bad(C, "all objects must be on the same layer"));
            }
            if let Some(group) = &object.group {
                groups.insert(group.clone());
            }
        }
        let layer_objects = layer_objects_ref(slide, layer.as_deref())?;
        let selected: BTreeSet<&str> = objects.iter().map(String::as_str).collect();
        let member_ids: Vec<String> = layer_objects
            .iter()
            .filter(|object| {
                selected.contains(object.id.as_str())
                    || object
                        .group
                        .as_ref()
                        .is_some_and(|group| groups.contains(group))
            })
            .map(|object| object.id.clone())
            .collect();
        if member_ids.len() < 2 {
            return Err(bad(C, "group needs at least 2 objects"));
        }
        let topmost = member_ids
            .iter()
            .filter_map(|id| layer_objects.iter().position(|object| &object.id == id))
            .max()
            .ok_or_else(|| bad(C, "group members are not on this layer"))?;
        let insert_at = topmost.saturating_add(1).saturating_sub(member_ids.len());
        let mut taken: BTreeSet<String> = slide.local_ids().map(str::to_owned).collect();
        taken.extend(all_group_ids(slide));
        taken.extend(all_former_group_ids(slide));
        let new_group = fresh_id_in("group", &taken);
        (layer, member_ids, insert_at, new_group, groups)
    };

    let member_set: BTreeSet<&str> = member_ids.iter().map(String::as_str).collect();
    let count = {
        let slide = slide_mut(s, &sid)?;
        let layer_objects = objects_vec_mut(slide, layer.as_deref())?;
        let mut extracted: Vec<Object> = Vec::new();
        let mut index = 0usize;
        while index < layer_objects.len() {
            if member_set.contains(layer_objects[index].id.as_str()) {
                extracted.push(layer_objects.remove(index));
            } else {
                index = index.saturating_add(1);
            }
        }
        for object in &mut extracted {
            object.group = Some(new_group.clone());
            object.former_group = None;
        }
        let count = extracted.len();
        let at = insert_at.min(layer_objects.len());
        for (offset, object) in extracted.into_iter().enumerate() {
            layer_objects.insert(at.saturating_add(offset), object);
        }
        count
    };
    // A spotlight that followed a group now follows the merged group.
    super::spotlight::rewrite_targets(slide_mut(s, &sid)?, None, &|target| {
        old_groups.contains(target).then(|| vec![new_group.clone()])
    });
    super::spotlight::sync_frames(slide_mut(s, &sid)?);
    let _ = cleanup_empty_groups_and_triggers(s, &sid)?;

    keep_valid(s, was_valid)?;
    Ok(json!({ "group": new_group, "objects": count }))
}

pub(super) fn object_ungroup(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.ungroup";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let objects = objects_param(C, p)?;

    let groups: BTreeSet<String> = {
        let slide = s
            .course
            .slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        let mut groups = BTreeSet::new();
        for id in &objects {
            let (object, _) = slide.object(id).ok_or_else(|| {
                EngineError::NotFound(format!("object {id:?} is not on slide {sid:?}"))
            })?;
            if let Some(group) = &object.group {
                groups.insert(group.clone());
            }
        }
        groups
    };
    if groups.is_empty() {
        return Ok(json!({ "objects": 0 }));
    }

    let mut count = 0usize;
    {
        let slide = slide_mut(s, &sid)?;
        let mut released: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for object in slide.objects.iter_mut().chain(
            slide
                .layers
                .iter_mut()
                .flat_map(|layer| layer.objects.iter_mut()),
        ) {
            if let Some(group) = object.group.clone().filter(|group| groups.contains(group)) {
                released
                    .entry(group.clone())
                    .or_default()
                    .push(object.id.clone());
                object.group = None;
                object.former_group = Some(group);
                count = count.saturating_add(1);
            }
        }
        // A spotlight that followed a group follows each former member instead.
        super::spotlight::rewrite_targets(slide, None, &|target| released.get(target).cloned());
    }
    let _ = cleanup_empty_groups_and_triggers(s, &sid)?;
    keep_valid(s, was_valid)?;
    Ok(json!({ "objects": count }))
}

fn is_valid_group_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub(super) fn object_regroup(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.regroup";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let objects = object_or_objects_param(C, p)?;

    let (layer, member_ids, insert_at, restored_id) = {
        let slide = s
            .course
            .slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        let mut layer: Option<String> = None;
        let mut former_id: Option<String> = None;
        for (index, id) in objects.iter().enumerate() {
            let (object, owner) = slide.object(id).ok_or_else(|| {
                EngineError::NotFound(format!("object {id:?} is not on slide {sid:?}"))
            })?;
            if object.group.is_some() {
                return Err(bad(C, "object is already in a group"));
            }
            let fg = object
                .former_group
                .as_ref()
                .ok_or_else(|| bad(C, "object has no former group to regroup"))?;
            let owner = owner.map(str::to_owned);
            if index == 0 {
                layer = owner;
                former_id = Some(fg.clone());
            } else {
                if layer != owner {
                    return Err(bad(C, "all objects must be on the same layer"));
                }
                if former_id.as_deref() != Some(fg.as_str()) {
                    return Err(bad(C, "all objects must share the same former group"));
                }
            }
        }
        let former_id = former_id.ok_or_else(|| bad(C, "need at least one object"))?;
        let layer_objects = layer_objects_ref(slide, layer.as_deref())?;
        let member_ids: Vec<String> = layer_objects
            .iter()
            .filter(|o| o.group.is_none() && o.former_group.as_deref() == Some(former_id.as_str()))
            .map(|o| o.id.clone())
            .collect();
        if member_ids.len() < 2 {
            return Err(bad(
                C,
                "regroup needs at least 2 former members on this layer",
            ));
        }
        let topmost = member_ids
            .iter()
            .filter_map(|id| layer_objects.iter().position(|object| &object.id == id))
            .max()
            .ok_or_else(|| bad(C, "former group members are not on this layer"))?;
        let insert_at = topmost.saturating_add(1).saturating_sub(member_ids.len());
        let mut taken: BTreeSet<String> = slide.local_ids().map(str::to_owned).collect();
        taken.extend(all_group_ids(slide));
        let restored_id = if !taken.contains(&former_id) && is_valid_group_id(&former_id) {
            former_id
        } else {
            taken.extend(all_former_group_ids(slide));
            fresh_id_in("group", &taken)
        };
        (layer, member_ids, insert_at, restored_id)
    };

    let member_set: BTreeSet<&str> = member_ids.iter().map(String::as_str).collect();
    let count = {
        let slide = slide_mut(s, &sid)?;
        let layer_objects = objects_vec_mut(slide, layer.as_deref())?;
        let mut extracted: Vec<Object> = Vec::new();
        let mut index = 0usize;
        while index < layer_objects.len() {
            if member_set.contains(layer_objects[index].id.as_str()) {
                extracted.push(layer_objects.remove(index));
            } else {
                index = index.saturating_add(1);
            }
        }
        for object in &mut extracted {
            object.group = Some(restored_id.clone());
            object.former_group = None;
        }
        let count = extracted.len();
        let at = insert_at.min(layer_objects.len());
        for (offset, object) in extracted.into_iter().enumerate() {
            layer_objects.insert(at.saturating_add(offset), object);
        }
        count
    };
    super::spotlight::sync_frames(slide_mut(s, &sid)?);
    keep_valid(s, was_valid)?;
    Ok(json!({ "group": restored_id, "objects": count }))
}

pub(super) fn group_set_interactive(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "group.set_interactive";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let group_id: String = req(C, p, "group")?;
    let interactive: bool = req(C, p, "interactive")?;
    let name_param: Option<String> = match opt::<String>(C, p, "name")? {
        Some(n) => Some(text(C, n, "name")?),
        None => None,
    };

    if interactive {
        let (owner, effective_id, rewrite_members, derived_name) = {
            let slide = s
                .course
                .slide(&sid)
                .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;

            let mut owners: Vec<(Option<String>, Vec<&Object>)> = Vec::new();
            let base_members: Vec<&Object> = slide
                .objects
                .iter()
                .filter(|o| o.group.as_deref() == Some(group_id.as_str()))
                .collect();
            if !base_members.is_empty() {
                owners.push((None, base_members));
            }
            for layer in &slide.layers {
                let layer_members: Vec<&Object> = layer
                    .objects
                    .iter()
                    .filter(|o| o.group.as_deref() == Some(group_id.as_str()))
                    .collect();
                if !layer_members.is_empty() {
                    owners.push((Some(layer.id.clone()), layer_members));
                }
            }
            if owners.is_empty() {
                return Err(EngineError::NotFound(format!(
                    "group {group_id:?} is not on slide {sid:?}"
                )));
            }
            if owners.len() > 1 {
                return Err(bad(
                    C,
                    "all group members must be on the same layer to make an interactive group",
                ));
            }
            let Some((owner, members)) = owners.into_iter().next() else {
                return Err(EngineError::NotFound(format!(
                    "group {group_id:?} is not on slide {sid:?}"
                )));
            };
            if members.len() < 2 {
                return Err(bad(C, "interactive group needs at least 2 members"));
            }
            for member in &members {
                if coursecraft_course::is_disallowed_interactive_group_member(
                    member,
                    slide.question.as_ref(),
                ) {
                    return Err(bad(
                        C,
                        format!(
                            "interactive group cannot contain {:?} (inputs, scrolling panels, web, media, markers, tables, draggable objects, and question items are not allowed)",
                            member.id
                        ),
                    ));
                }
            }

            let collides_with_other_group = slide
                .group(&group_id)
                .is_some_and(|(_, existing_owner)| existing_owner != owner.as_deref());
            let collides = slide.object(&group_id).is_some()
                || slide.layer(&group_id).is_some()
                || collides_with_other_group
                || validate_id(C, &group_id).is_err();

            let (effective_id, rewrite_members) = if collides {
                let mut taken: BTreeSet<String> = slide.local_ids().map(str::to_owned).collect();
                taken.extend(all_group_ids(slide));
                taken.extend(all_former_group_ids(slide));
                (fresh_id_in("grp-", &taken), true)
            } else {
                (group_id.clone(), false)
            };

            let derived_name = derive_group_name(&members);
            (owner, effective_id, rewrite_members, derived_name)
        };

        // Never move, rewrite, or delete existing member triggers when opting in.
        let slide = slide_mut(s, &sid)?;
        if rewrite_members {
            let layer_objects = objects_vec_mut(slide, owner.as_deref())?;
            for obj in layer_objects.iter_mut() {
                if obj.group.as_deref() == Some(group_id.as_str()) {
                    obj.group = Some(effective_id.clone());
                }
            }
        }
        let groups = groups_vec_mut(slide, owner.as_deref())?;
        if let Some(existing) = groups.iter_mut().find(|g| g.id == effective_id) {
            existing.interactive = true;
            if let Some(n) = name_param {
                existing.name = n;
            } else if existing.name.trim().is_empty() {
                existing.name = derived_name;
            }
        } else {
            groups.push(Group {
                id: effective_id.clone(),
                name: name_param.unwrap_or(derived_name),
                interactive: true,
                initial_state: "normal".to_owned(),
                focus_order: None,
                description: None,
                entrance: None,
                exit: None,
                emphasis: Vec::new(),
            });
        }

        keep_valid(s, was_valid)?;
        Ok(json!({ "group": effective_id }))
    } else {
        let has_record = {
            let slide = s
                .course
                .slide(&sid)
                .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
            let has_record = slide.group(&group_id).is_some();
            if !has_record && slide.group_members(&group_id).is_empty() {
                return Err(EngineError::NotFound(format!(
                    "group {group_id:?} is not on slide {sid:?}"
                )));
            }
            if has_record {
                let has_trigger = slide
                    .triggers
                    .iter()
                    .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
                    .any(|t| trigger_references_target(t, &group_id))
                    || slide
                        .question
                        .as_ref()
                        .and_then(|q| q.correct_when.as_ref())
                        .is_some_and(|c| condition_references_target(c, &group_id))
                    || slide
                        .lock_conditions()
                        .any(|c| condition_references_target(c, &group_id));
                if has_trigger {
                    return Err(EngineError::Invalid(
                        "Cannot remove button behaviour while triggers reference this group; delete or retarget those triggers first".to_owned(),
                    ));
                }
            }
            has_record
        };
        if !has_record {
            s.skip_undo = true;
            return Ok(json!({ "group": group_id }));
        }

        let slide = slide_mut(s, &sid)?;
        let mut changed = false;
        let update_list = |groups: &mut Vec<Group>, changed: &mut bool| {
            let before = groups.len();
            for g in groups.iter_mut().filter(|g| g.id == group_id) {
                if g.interactive
                    || g.initial_state != "normal"
                    || g.focus_order.is_some()
                    || g.description.is_some()
                {
                    *changed = true;
                }
                g.interactive = false;
                g.initial_state = "normal".to_owned();
                g.focus_order = None;
                g.description = None;
                if !g.has_animation() && !g.name.is_empty() {
                    g.name.clear();
                    *changed = true;
                }
            }
            groups.retain(|g| g.id != group_id || !g.is_plain_empty());
            if groups.len() != before {
                *changed = true;
            }
        };
        update_list(&mut slide.groups, &mut changed);
        for layer in &mut slide.layers {
            update_list(&mut layer.groups, &mut changed);
        }
        if !changed {
            s.skip_undo = true;
            return Ok(json!({ "group": group_id }));
        }

        keep_valid(s, was_valid)?;
        Ok(json!({ "group": group_id }))
    }
}

pub(super) fn group_update(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "group.update";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let gid: String = req(C, p, "group")?;
    let name: Option<String> = match opt::<String>(C, p, "name")? {
        Some(n) => Some(text(C, n, "name")?),
        None => None,
    };
    let initial_state: Option<String> = match opt::<String>(C, p, "initial_state")? {
        Some(is) => {
            let is = text(C, is, "initial_state")?;
            if is.trim().is_empty() {
                return Err(bad(C, "initial_state is empty"));
            }
            Some(is)
        }
        None => None,
    };
    let map = obj(C, p)?;
    let focus_order_patch: Option<Option<u32>> = if let Some(v) = map.get("focus_order") {
        let parsed = match v {
            Json::Null => None,
            Json::Number(n) => {
                let Some(value) = n.as_u64().filter(|n| *n <= u64::from(u32::MAX)) else {
                    return Err(bad(
                        C,
                        "`focus_order` must be an unsigned 32-bit integer or null",
                    ));
                };
                #[allow(clippy::cast_possible_truncation)]
                Some(value as u32)
            }
            _ => {
                return Err(bad(
                    C,
                    "`focus_order`: expected an unsigned integer or null",
                ));
            }
        };
        Some(parsed)
    } else {
        None
    };
    let description_patch: Option<Option<String>> = if let Some(v) = map.get("description") {
        let parsed = match v {
            Json::Null => None,
            Json::String(desc) => {
                let desc = text(C, desc.clone(), "description")?;
                if desc.trim().is_empty() {
                    None
                } else {
                    Some(desc)
                }
            }
            _ => return Err(bad(C, "`description`: expected string or null")),
        };
        Some(parsed)
    } else {
        None
    };

    let owner = {
        let slide = s
            .course
            .slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        let (_, owner) = slide.group(&gid).ok_or_else(|| {
            EngineError::NotFound(format!("group {gid:?} is not on slide {sid:?}"))
        })?;
        if let Some(ref state) = initial_state
            && !slide.group_has_state(&gid, state)
        {
            return Err(bad(
                C,
                format!("state {state:?} is not defined on group {gid:?}"),
            ));
        }
        owner.map(str::to_owned)
    };

    let slide = slide_mut(s, &sid)?;
    let groups = groups_vec_mut(slide, owner.as_deref())?;
    let group = groups
        .iter_mut()
        .find(|g| g.id == gid)
        .ok_or_else(|| EngineError::NotFound(format!("group {gid:?} is not on slide {sid:?}")))?;
    if let Some(n) = name {
        group.name = n;
    }
    if let Some(is) = initial_state {
        group.initial_state = is;
    }
    if let Some(fo) = focus_order_patch {
        group.focus_order = fo;
    }
    if let Some(desc) = description_patch {
        group.description = desc;
    }

    keep_valid(s, was_valid)?;
    Ok(json!({ "group": gid }))
}

pub(super) fn object_duplicate(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.duplicate";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let objects: Option<Vec<String>> = opt(C, p, "objects")?;
    let dx: f32 = opt(C, p, "dx")?.unwrap_or(20.0);
    let dy: f32 = opt(C, p, "dy")?.unwrap_or(20.0);
    if !dx.is_finite() || !dy.is_finite() {
        return Err(bad(C, "dx and dy must be finite"));
    }
    let mut ids: Vec<String> = Vec::new();
    if let Some(objects) = objects {
        for id in objects {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    } else {
        ids.push(req(C, p, "object")?);
    }
    if ids.is_empty() {
        return Err(bad(C, "`objects` is empty"));
    }

    let (sources, mut taken, source_groups, copies) = {
        let slide = s
            .course
            .slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        let mut sources = Vec::new();
        for id in &ids {
            let (object, layer) = slide.object(id).ok_or_else(|| {
                EngineError::NotFound(format!("object {id:?} is not on slide {sid:?}"))
            })?;
            sources.push((object.clone(), layer.map(str::to_owned)));
        }
        let mut taken: BTreeSet<String> = slide.local_ids().map(str::to_owned).collect();
        taken.extend(all_group_ids(slide));
        taken.extend(all_former_group_ids(slide));
        taken.extend(super::master_link_ids(&s.course, &sid));
        let mut source_groups: BTreeMap<(Option<String>, String), Group> = BTreeMap::new();
        for g in &slide.groups {
            source_groups.insert((None, g.id.clone()), g.clone());
        }
        for layer in &slide.layers {
            for g in &layer.groups {
                source_groups.insert((Some(layer.id.clone()), g.id.clone()), g.clone());
            }
        }
        let chosen: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
        (
            sources,
            taken,
            source_groups,
            slide.whole_component_copies(&chosen),
        )
    };

    // A master holds at most one title placeholder; duplicating it would
    // create a second, which validation alone would only catch after the
    // copy landed (and not at all on an already-invalid course).
    if s.course.master(&sid).is_some()
        && sources.iter().any(|(object, _)| {
            object.placeholder == Some(coursecraft_course::PlaceholderKind::Title)
        })
    {
        return Err(bad(
            C,
            format!("master {sid:?} already has a title placeholder"),
        ));
    }

    let mut group_map: BTreeMap<(Option<String>, String), String> = BTreeMap::new();
    let mut copy_map: BTreeMap<String, String> = BTreeMap::new();
    let mut cloned: Vec<(Object, Option<String>)> = Vec::new();
    let mut new_ids: Vec<String> = Vec::new();
    // A group needs two members: copying fewer leaves the copy ungrouped, with no Group record.
    let mut member_counts: BTreeMap<(Option<String>, String), usize> = BTreeMap::new();
    for (object, layer) in &sources {
        if let Some(group) = &object.group {
            *member_counts
                .entry((layer.clone(), group.clone()))
                .or_insert(0) += 1;
        }
    }
    for (mut object, layer) in sources {
        let new_id = fresh_id_in(kind_prefix(&object.kind), &taken);
        taken.insert(new_id.clone());
        copy_map.insert(object.id.clone(), new_id.clone());
        object.id = new_id.clone();
        let mut frame = object.frame;
        frame.x += dx;
        frame.y += dy;
        object.set_frame_moving_states(frame);
        object.former_group = None;
        // The original already fills its place.
        object.place = None;
        if let Some(old_group) = object.group.clone() {
            let key = (layer.clone(), old_group);
            if member_counts.get(&key).copied().unwrap_or(0) < 2
                && !copies.iter().any(|c| c.group == key.1)
            {
                object.group = None;
            } else {
                let new_group = group_map.entry(key).or_insert_with(|| {
                    let fresh = fresh_id_in("group", &taken);
                    taken.insert(fresh.clone());
                    fresh
                });
                object.group = Some(new_group.clone());
            }
        }
        new_ids.push(new_id);
        cloned.push((object, layer));
    }
    for (object, _) in &mut cloned {
        remap_object_glue(object, &copy_map);
    }
    for (object, layer) in &mut cloned {
        super::spotlight::remap_copied_targets(&mut object.kind, &|target| {
            copy_map
                .get(target)
                .cloned()
                .or_else(|| group_map.get(&(layer.clone(), target.to_owned())).cloned())
        });
    }

    let mut cloned_groups: Vec<(Option<String>, Group)> = Vec::new();
    for ((owner, old_group), new_group) in &group_map {
        let Some(src_group) = source_groups.get(&(owner.clone(), old_group.clone())) else {
            continue;
        };
        let mut g = src_group.clone();
        g.id = new_group.clone();
        if g.interactive {
            let members: Vec<&Object> = cloned
                .iter()
                .filter(|(o, l)| l == owner && o.group.as_deref() == Some(new_group.as_str()))
                .map(|(o, _)| o)
                .collect();
            if !members_have_state(&members, &g.initial_state) {
                g.initial_state = "normal".to_owned();
            }
        }
        cloned_groups.push((owner.clone(), g));
    }

    let slide = slide_mut(s, &sid)?;
    for (object, layer) in cloned {
        objects_vec_mut(slide, layer.as_deref())?.push(object);
    }
    for (owner, group) in cloned_groups {
        groups_vec_mut(slide, owner.as_deref())?.push(group);
    }
    // The copy of a whole component copy follows the component too.
    let groups: BTreeMap<String, String> = group_map
        .into_iter()
        .map(|((_, old), new)| (old, new))
        .collect();
    slide.add_component_copies(&copies, &groups, &copy_map);
    super::spotlight::sync_frames(slide);
    s.course.copy_component_triggers(&sid, &groups, &copy_map);

    keep_valid(s, was_valid)?;
    let first = new_ids.first().cloned().unwrap_or_default();
    Ok(json!({ "id": first, "ids": new_ids }))
}

fn collect_paste_source_groups(
    cmd: &str,
    src_slide: Option<&Slide>,
    groups_param: Vec<Group>,
) -> Result<BTreeMap<String, Group>> {
    let mut source_groups: BTreeMap<String, Group> = BTreeMap::new();
    if let Some(src_slide) = src_slide {
        for g in &src_slide.groups {
            source_groups.insert(g.id.clone(), g.clone());
        }
        for l in &src_slide.layers {
            for g in &l.groups {
                source_groups.insert(g.id.clone(), g.clone());
            }
        }
    }
    for mut g in groups_param {
        g.name = text(cmd, g.name, "name")?;
        if let Some(desc) = g.description {
            let desc = text(cmd, desc, "description")?;
            g.description = if desc.trim().is_empty() {
                None
            } else {
                Some(desc)
            };
        }
        source_groups.insert(g.id.clone(), g);
    }
    Ok(source_groups)
}

pub(super) fn object_paste(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.paste";
    let was_valid = s.is_playable();
    let p = super::resource_copy::with_files_here(C, p, &mut s.course, false)?;
    let p: &Json = &p;
    let sid: String = req(C, p, "slide")?;
    let layer: Option<String> = opt(C, p, "layer")?;
    let objects: Vec<Object> = req(C, p, "objects")?;
    let mut triggers: Vec<Trigger> = opt(C, p, "triggers")?.unwrap_or_default();
    let groups_param: Vec<Group> = opt(C, p, "groups")?.unwrap_or_default();
    let offset: Option<f32> = opt(C, p, "offset")?;
    let source_slide: Option<String> = opt(C, p, "source_slide")?;
    let source_uid: Option<String> = opt(C, p, "source_uid")?;
    let source_layer: Option<String> = opt(C, p, "source_layer")?;
    let origin = TriggerOrigin {
        slide: source_slide.as_deref(),
        uid: source_uid.as_deref(),
        layer: source_layer.as_deref(),
    };
    let clamp = opt::<bool>(C, p, "clamp")?.unwrap_or(true);

    if objects.is_empty() {
        return Err(bad(C, "`objects` is empty"));
    }
    if objects.len() > 500 || triggers.len() > 1000 || groups_param.len() > 500 {
        return Err(bad(C, "clipboard payload is too large"));
    }
    let offset = offset.unwrap_or(20.0);
    if !offset.is_finite() || offset.abs() > 100_000.0 {
        return Err(bad(C, "offset must be finite and within ±100000"));
    }
    for object in &objects {
        let frame = object.frame;
        if ![frame.x, frame.y, frame.w, frame.h]
            .iter()
            .all(|value| value.is_finite())
            || frame.w <= 0.0
            || frame.h <= 0.0
            || frame.x.abs() > 100_000.0
            || frame.y.abs() > 100_000.0
            || frame.w > 100_000.0
            || frame.h > 100_000.0
        {
            return Err(bad(
                C,
                "object frame values must be finite, positive and within ±100000",
            ));
        }
    }

    let slide_size = s.course.slide_size;
    let is_master = s.course.master(&sid).is_some();
    if is_master {
        if layer.is_some() {
            return Err(bad(C, "a master has no layers"));
        }
        if objects
            .iter()
            .any(|object| matches!(object.kind, ObjectKind::Spotlight { .. }))
        {
            return Err(bad(C, MASTER_SPOTLIGHT));
        }
        if objects
            .iter()
            .any(|object| matches!(object.kind, ObjectKind::Chart { .. }))
        {
            return Err(bad(C, MASTER_CHART));
        }
        for object in &objects {
            if let Some(ph) = object.placeholder
                && !ph.matches_kind(&object.kind)
            {
                return Err(bad(
                    C,
                    format!(
                        "object {:?} does not match its {} placeholder kind",
                        object.id,
                        ph.id()
                    ),
                ));
            }
        }
        let payload_titles = objects
            .iter()
            .filter(|object| object.placeholder == Some(PlaceholderKind::Title))
            .count();
        let existing_titles = s.course.master(&sid).map_or(0, |master| {
            master
                .objects
                .iter()
                .filter(|object| object.placeholder == Some(PlaceholderKind::Title))
                .count()
        });
        if payload_titles.saturating_add(existing_titles) > 1 {
            return Err(bad(
                C,
                format!("master {sid:?} would hold more than one title placeholder"),
            ));
        }
    } else if objects.iter().any(|object| object.placeholder.is_some()) {
        return Err(bad(C, "placeholders can only be pasted onto a master"));
    }
    if let Some(slide) = s.course.slide(&sid) {
        for trigger in &mut triggers {
            slide.settle_pasted_seek(&mut trigger.action, origin, layer.as_deref());
        }
    }
    let same_slide = s
        .course
        .slide(&sid)
        .is_some_and(|slide| origin.is_slide(slide));
    let (mut taken, layers): (BTreeSet<String>, BTreeMap<String, String>) = {
        let slide = s
            .course
            .slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        if let Some(ref lid) = layer
            && slide.layer(lid).is_none()
        {
            return Err(EngineError::NotFound(format!(
                "layer {lid:?} is not on slide {sid:?}"
            )));
        }
        let mut taken: BTreeSet<String> = slide.local_ids().map(str::to_owned).collect();
        taken.extend(all_group_ids(slide));
        taken.extend(all_former_group_ids(slide));
        taken.extend(super::master_link_ids(&s.course, &sid));
        (
            taken,
            if same_slide {
                slide
                    .layers
                    .iter()
                    .map(|l| (l.id.clone(), l.id.clone()))
                    .collect()
            } else {
                BTreeMap::new()
            },
        )
    };

    let src_sid = source_slide.as_deref().unwrap_or(&sid);
    // A whole copy of a component pastes as one more copy of it.
    let chosen: BTreeSet<&str> = objects.iter().map(|o| o.id.as_str()).collect();
    let mut arrivals = super::component::Arrivals::read(C, p, &s.course, &objects, || {
        s.course
            .slide(src_sid)
            .map(|source| source.component_copies_with(&chosen, &triggers))
            .unwrap_or_default()
    })?;
    let source_groups = collect_paste_source_groups(C, s.course.slide(src_sid), groups_param)?;

    let mut object_map: BTreeMap<String, String> = BTreeMap::new();
    let mut pasted: Vec<Object> = Vec::with_capacity(objects.len());
    let mut ids: Vec<String> = Vec::with_capacity(objects.len());

    // A pasted object keeps its place only on a base layer where it exists and is free.
    let places = if layer.is_none() && s.course.master(&sid).is_none() {
        super::design::slide_places(&s.course, &sid)
    } else {
        BTreeMap::new()
    };
    let mut filled: BTreeSet<String> = s.course.slide(&sid).map_or_else(BTreeSet::new, |slide| {
        places
            .keys()
            .filter(|p| slide.place_is_filled(p))
            .cloned()
            .collect()
    });

    for mut object in objects {
        if super::design::place_unavailable(&places, &filled, &object) {
            object.place = None;
        } else if let Some(place) = &object.place {
            filled.insert(place.clone());
        }
        let new_id = fresh_id_in(kind_prefix(&object.kind), &taken);
        taken.insert(new_id.clone());
        object_map.insert(object.id.clone(), new_id.clone());
        object.id = new_id.clone();
        let mut frame = object.frame;
        frame.x += offset;
        frame.y += offset;
        if clamp {
            clamp_frame(&mut frame, slide_size);
        } else {
            let limit = coursecraft_course::MAX_OBJECT_FRAME_SIZE;
            if frame.x.abs() > limit || frame.y.abs() > limit {
                return Err(bad(C, "offset puts an object outside ±100000"));
            }
        }
        object.set_frame_moving_states(frame);
        ids.push(new_id);
        pasted.push(object);
    }

    remap_object_glues(&mut pasted, &object_map);

    let mut group_map: BTreeMap<String, String> = BTreeMap::new();
    // A group needs two members: pasting fewer leaves the copy ungrouped, with no Group record.
    let mut member_counts: BTreeMap<String, usize> = BTreeMap::new();
    for object in &pasted {
        if let Some(group) = &object.group {
            *member_counts.entry(group.clone()).or_insert(0) += 1;
        }
    }
    for object in &mut pasted {
        object.former_group = None;
        if let Some(old_group) = object.group.clone() {
            if member_counts.get(&old_group).copied().unwrap_or(0) < 2
                && !arrivals.copies.iter().any(|c| c.group == old_group)
            {
                object.group = None;
                continue;
            }
            let new_group = group_map.entry(old_group).or_insert_with(|| {
                let fresh = fresh_id_in("group", &taken);
                taken.insert(fresh.clone());
                fresh
            });
            object.group = Some(new_group.clone());
        }
    }

    for object in &mut pasted {
        super::spotlight::remap_copied_targets(&mut object.kind, &|target| {
            object_map
                .get(target)
                .or_else(|| group_map.get(target))
                .cloned()
        });
    }

    let mut pasted_groups: Vec<Group> = Vec::new();
    let mut trigger_targets = object_map.clone();
    let target_question = s.course.slide(&sid).and_then(|sl| sl.question.as_ref());
    for (old_group, new_group) in &group_map {
        let Some(src_group) = source_groups.get(old_group) else {
            continue;
        };
        let members: Vec<&Object> = pasted
            .iter()
            .filter(|o| o.group.as_deref() == Some(new_group.as_str()))
            .collect();
        if members.is_empty() {
            continue;
        }
        let mut g = src_group.clone();
        g.id = new_group.clone();
        if g.interactive {
            if members.iter().any(|m| {
                coursecraft_course::is_disallowed_interactive_group_member(m, target_question)
            }) {
                continue;
            }
            if !members_have_state(&members, &g.initial_state) {
                g.initial_state = "normal".to_owned();
            }
            trigger_targets.insert(old_group.clone(), new_group.clone());
        }
        pasted_groups.push(g);
    }

    let owner = layer.as_deref().filter(|_| same_slide);
    let (kept, places) = paste_triggers(triggers, &trigger_targets, &layers, &s.course, owner);
    let skipped = places.iter().filter(|place| place.is_none()).count();

    let slide = slide_mut(s, &sid)?;
    let base = match &layer {
        Some(lid) => {
            let target = layer_mut(slide, lid)?;
            let base = target.triggers.len();
            target.objects.extend(pasted);
            target.groups.extend(pasted_groups);
            target.triggers.extend(kept);
            base
        }
        None => {
            let base = slide.triggers.len();
            slide.objects.extend(pasted);
            slide.groups.extend(pasted_groups);
            slide.triggers.extend(kept);
            base
        }
    };
    arrivals.land(&places, base);
    let slide = slide_mut(s, &sid)?;
    slide.settle_seek_cues(layer.as_deref(), base);
    slide.add_component_copies(&arrivals.copies, &group_map, &object_map);
    arrivals.settle(&mut s.course, &sid, &group_map)?;
    let slide = slide_mut(s, &sid)?;
    // The component may have lost or gained a part since the copy was made.
    ids.retain(|id| slide.object(id).is_some());
    super::component::add_new_parts(slide, &group_map, &mut ids);
    super::spotlight::sync_frames(slide);

    keep_valid(s, was_valid)?;
    let first = ids.first().cloned().unwrap_or_default();
    Ok(json!({
        "id": first,
        "ids": ids,
        "skipped": skipped.saturating_add(arrivals.skipped),
        "detached": arrivals.detached,
    }))
}

/// The pasted triggers with the ids they have here, and for each one given where it is among
/// them; one that names something that did not come along is left out.
fn paste_triggers(
    triggers: Vec<Trigger>,
    targets: &BTreeMap<String, String>,
    layers: &BTreeMap<String, String>,
    course: &Course,
    owner: Option<&str>,
) -> (Vec<Trigger>, Vec<Option<usize>>) {
    let mut kept: Vec<Trigger> = Vec::with_capacity(triggers.len());
    let mut places = Vec::with_capacity(triggers.len());
    for mut trigger in triggers {
        let came = remap_trigger(&mut trigger, targets, layers, course, None, owner, false);
        places.push(came.then_some(kept.len()));
        if came {
            kept.push(trigger);
        }
    }
    (kept, places)
}

pub(super) fn object_set_frame(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_frame";
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let frame: Rect = req(C, p, "frame")?;
    {
        let obj = find_object_mut(slide_mut(s, &sid)?, &oid)?;
        validate_object_frame(C, frame, &obj.kind)?;
        if obj.frame == frame {
            s.skip_undo = true;
            return Ok(Json::Null);
        }
    }
    let was_valid = s.is_playable();
    let obj = find_object_mut(slide_mut(s, &sid)?, &oid)?;
    let width_changed =
        frame.w.is_finite() && obj.frame.w.is_finite() && (frame.w - obj.frame.w).abs() > 0.5;
    let height_changed =
        frame.h.is_finite() && obj.frame.h.is_finite() && (frame.h - obj.frame.h).abs() > 0.5;
    let mut frame = frame;
    if let ObjectKind::Text {
        text,
        runs,
        paragraphs,
        autofit,
        point_text,
        style,
        ..
    } = &mut obj.kind
    {
        if width_changed && *point_text {
            *point_text = false;
            style.wrap = true;
        } else if width_changed && !height_changed && !*point_text && *autofit == Autofit::Grow {
            super::text::fit_grow_text_frame(
                &mut frame, text, runs, style, paragraphs, None, false,
            );
        }
    }
    obj.set_frame_moving_states(frame);
    super::spotlight::sync_frames(slide_mut(s, &sid)?);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// Read `objects` when present, else the single `object` id. Deduplicated and
/// bounded, so one command can act on a multi-selection.
pub(super) fn object_or_objects_param(c: &str, p: &Json) -> Result<Vec<String>> {
    if let Some(objects) = opt::<Vec<String>>(c, p, "objects")? {
        let mut unique: Vec<String> = Vec::new();
        for id in objects {
            if !unique.contains(&id) {
                unique.push(id);
            }
        }
        if unique.is_empty() {
            return Err(bad(c, "`objects` is empty"));
        }
        return Ok(unique);
    }
    Ok(vec![req(c, p, "object")?])
}

pub(super) fn object_set_rotation(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_rotation";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let degrees: f32 = req(C, p, "degrees")?;
    if !degrees.is_finite() {
        return Err(bad(C, "`degrees` must be finite"));
    }
    let rotation = coursecraft_course::normalize_rotation(degrees);
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            if object.rotation != rotation {
                object.rotation = rotation;
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "rotation": rotation, "changed": changed }))
}

pub(super) fn object_flip(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.flip";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let axis: String = req(C, p, "axis")?;
    let horizontal = match axis.as_str() {
        "horizontal" => true,
        "vertical" => false,
        _ => return Err(bad(C, "`axis` must be horizontal or vertical")),
    };
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            if matches!(object.kind, ObjectKind::Chart { .. }) {
                continue;
            }
            if horizontal {
                object.flip_h = !object.flip_h;
                changed += 1;
            } else {
                object.flip_v = !object.flip_v;
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

pub(super) fn object_lock(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.lock";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let locked: bool = req(C, p, "locked")?;
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            if object.locked != locked {
                object.locked = locked;
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

pub(super) fn object_hide_in_editor(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.hide_in_editor";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let hidden: bool = req(C, p, "hidden")?;
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            if object.editor_hidden != hidden {
                object.editor_hidden = hidden;
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

/// The appearance of one object, as copied by the format painter.
struct Look {
    opacity: f32,
    shadow: Option<Shadow>,
    glow: Option<Glow>,
    backdrop: Option<Backdrop>,
    fill: Option<Color>,
    fill_style: Option<Option<FillStyle>>,
    outline: Option<Option<Outline>>,
    text_style: Option<TextStyle>,
    clear_button_style: bool,
    /// The reflection, soft edge and 3-D look of a shape, button or picture source.
    effects: Option<LookEffects>,
    /// A button source's border (carried only to other buttons).
    button_outline: Option<Option<Outline>>,
    /// The highlight and shadow the source's text has all through.
    run_extras: RunExtras,
    /// Display settings copied between charts (never data, titles, affixes, or min/max).
    chart_look: Option<ChartLook>,
}

/// Chart display settings carried by the format painter.
#[derive(Clone)]
struct ChartLook {
    legend: coursecraft_course::ChartLegendPosition,
    show_values: bool,
    slice_labels: Option<coursecraft_course::ChartSliceLabels>,
    patterns: bool,
    number_format: coursecraft_course::ChartNumberFormat,
    font: Option<String>,
    text_size: Option<f32>,
    bold: bool,
    italic: bool,
    text_color: Option<Color>,
    background: Option<Color>,
    series_colors: Vec<Option<Color>>,
}

/// The M88 effects the format painter carries between shapes, buttons and pictures.
#[derive(Clone)]
struct LookEffects {
    reflection: Option<Reflection>,
    soft_edge: Option<f32>,
    effect_3d: Option<Effect3d>,
}

/// Run formatting the format painter carries with the look: a highlight and a shadow
/// that every run of the source text has.
#[derive(Default, Clone, PartialEq)]
struct RunExtras {
    highlight: Option<Color>,
    shadow: bool,
}

fn run_extras_of(runs: &[TextRun]) -> RunExtras {
    let Some(first) = runs.first() else {
        return RunExtras::default();
    };
    let extras = RunExtras {
        highlight: first.highlight.clone(),
        shadow: first.shadow.unwrap_or(false),
    };
    let uniform = runs
        .iter()
        .all(|r| r.highlight == extras.highlight && r.shadow.unwrap_or(false) == extras.shadow);
    if uniform {
        extras
    } else {
        RunExtras::default()
    }
}

/// Clear the run look, then give every character the source's highlight and shadow.
fn paint_runs(text: &str, runs: &mut Vec<TextRun>, extras: &RunExtras) {
    coursecraft_course::clear_run_look(runs);
    if extras.highlight.is_none() && !extras.shadow {
        return;
    }
    let patch = coursecraft_course::TextRunPatch {
        highlight: Some(extras.highlight.clone()),
        shadow: extras.shadow.then_some(true),
        ..coursecraft_course::TextRunPatch::default()
    };
    *runs = coursecraft_course::apply_style_to_range(runs, text, (0, 0), &patch);
}

fn look_of(object: &Object) -> Look {
    let mut look = Look {
        opacity: object.opacity,
        shadow: object.shadow.clone(),
        glow: object.glow.clone(),
        backdrop: object.backdrop,
        fill: None,
        fill_style: None,
        outline: None,
        text_style: None,
        clear_button_style: false,
        effects: None,
        button_outline: None,
        run_extras: RunExtras::default(),
        chart_look: None,
    };
    match &object.kind {
        ObjectKind::Text { style, runs, .. } => {
            look.text_style = Some(style.clone());
            look.run_extras = run_extras_of(runs);
        }
        ObjectKind::Shape {
            fill,
            fill_style,
            outline,
            text,
            reflection,
            soft_edge,
            effect_3d,
            ..
        } => {
            look.effects = Some(LookEffects {
                reflection: reflection.clone(),
                soft_edge: *soft_edge,
                effect_3d: effect_3d.clone(),
            });
            look.fill = Some(fill.clone());
            look.fill_style = Some(fill_style.clone());
            look.outline = Some(outline.clone());
            look.text_style = text.as_ref().map(|t| t.style.clone());
            if let Some(t) = text {
                look.run_extras = run_extras_of(&t.runs);
            }
        }
        ObjectKind::Button {
            fill,
            fill_style,
            style,
            outline,
            reflection,
            soft_edge,
            effect_3d,
            ..
        } => {
            look.effects = Some(LookEffects {
                reflection: reflection.clone(),
                soft_edge: *soft_edge,
                effect_3d: effect_3d.clone(),
            });
            look.button_outline = Some(outline.clone());
            look.fill = Some(fill.clone());
            look.fill_style = Some(fill_style.clone());
            look.text_style = style.clone();
            look.clear_button_style = style.is_none();
        }
        ObjectKind::Image {
            reflection,
            soft_edge,
            effect_3d,
            ..
        } => {
            look.effects = Some(LookEffects {
                reflection: reflection.clone(),
                soft_edge: *soft_edge,
                effect_3d: effect_3d.clone(),
            });
        }
        ObjectKind::Path { path } => {
            if path.closed {
                look.fill = path.fill.clone();
                look.fill_style = Some(path.fill_style.clone());
            }
            look.outline = Some(Some(path.outline.clone()));
            look.text_style = path.text.as_ref().map(|t| t.style.clone());
            if let Some(t) = &path.text {
                look.run_extras = run_extras_of(&t.runs);
            }
        }
        ObjectKind::Chart {
            legend,
            show_values,
            slice_labels,
            patterns,
            number_format,
            font,
            text_size,
            bold,
            italic,
            text_color,
            background,
            series,
            ..
        } => {
            look.chart_look = Some(ChartLook {
                legend: *legend,
                show_values: *show_values,
                slice_labels: *slice_labels,
                patterns: *patterns,
                number_format: *number_format,
                font: font.clone(),
                text_size: *text_size,
                bold: *bold,
                italic: *italic,
                text_color: text_color.clone(),
                background: background.clone(),
                series_colors: series.iter().map(|s| s.color.clone()).collect(),
            });
        }
        _ => {}
    }
    look
}

fn apply_chart_look_to_text(
    text: &str,
    style: &mut TextStyle,
    runs: &mut Vec<TextRun>,
    chart: &ChartLook,
) {
    if let Some(font) = &chart.font
        && !font.is_empty()
    {
        style.font.clone_from(font);
    }
    if let Some(color) = &chart.text_color {
        style.color.clone_from(color);
    }
    let patch = coursecraft_course::TextRunPatch {
        font: chart.font.as_ref().filter(|f| !f.is_empty()).cloned(),
        color: chart.text_color.clone(),
        ..coursecraft_course::TextRunPatch::default()
    };
    if patch.font.is_some() || patch.color.is_some() {
        *runs = coursecraft_course::apply_style_to_range(runs, text, (0, 0), &patch);
    }
}

fn apply_chart_look_to_button(style: &mut Option<TextStyle>, chart: &ChartLook) {
    let has_font = chart.font.as_ref().is_some_and(|f| !f.is_empty());
    if !has_font && chart.text_color.is_none() {
        return;
    }
    let next = style.get_or_insert_with(TextStyle::default);
    if let Some(font) = &chart.font
        && !font.is_empty()
    {
        next.font.clone_from(font);
    }
    if let Some(color) = &chart.text_color {
        next.color.clone_from(color);
    }
}

fn apply_chart_look_to_table(rows: &mut [coursecraft_course::TableRow], chart: &ChartLook) {
    for row in rows {
        for cell in &mut row.cells {
            apply_chart_look_to_text(&cell.text, &mut cell.style, &mut cell.runs, chart);
        }
    }
}

fn apply_look_to_shape_text(t: &mut coursecraft_course::ShapeText, look: &Look) {
    if let Some(src) = &look.text_style {
        t.style = src.clone();
        paint_runs(&t.text, &mut t.runs, &look.run_extras);
    } else if let Some(chart) = &look.chart_look {
        apply_chart_look_to_text(&t.text, &mut t.style, &mut t.runs, chart);
    }
}

fn apply_look_to_chart(kind: &mut ObjectKind, look: &Look) {
    let ObjectKind::Chart {
        legend,
        show_values,
        slice_labels,
        patterns,
        number_format,
        font,
        text_size,
        bold,
        italic,
        text_color,
        background,
        series,
        chart_kind,
        categories,
        ..
    } = kind
    else {
        return;
    };
    if let Some(chart) = &look.chart_look {
        if chart_kind.is_pie_like()
            && let Some(first) = series.first_mut()
            && let Some(color) = chart.series_colors.first()
        {
            super::chart::keep_automatic_slices(first, color.as_ref(), categories.len());
        }
        *legend = chart.legend;
        *show_values = chart.show_values;
        *slice_labels = chart.slice_labels;
        *patterns = chart.patterns;
        *number_format = chart.number_format;
        font.clone_from(&chart.font);
        *text_size = chart.text_size;
        *bold = chart.bold;
        *italic = chart.italic;
        text_color.clone_from(&chart.text_color);
        background.clone_from(&chart.background);
        for (dst, src_color) in series.iter_mut().zip(&chart.series_colors) {
            dst.color.clone_from(src_color);
        }
    } else if let Some(src) = &look.text_style {
        *font = (!src.font.is_empty()).then(|| src.font.clone());
        *text_color = Some(src.color.clone());
        *bold = coursecraft_course::effective_weight(src.bold, src.weight) >= 600;
        *italic = src.italic;
    }
}

/// The M88 effects of the source, on an object that has the three fields.
fn apply_effects(
    look: &Look,
    reflection: &mut Option<Reflection>,
    soft_edge: &mut Option<f32>,
    effect_3d: &mut Option<Effect3d>,
) {
    if let Some(fx) = &look.effects {
        reflection.clone_from(&fx.reflection);
        *soft_edge = fx.soft_edge;
        effect_3d.clone_from(&fx.effect_3d);
    }
}

/// Returns true when anything changed.
fn apply_look(object: &mut Object, look: &Look) -> bool {
    let before = object.clone();
    object.opacity = look.opacity;
    object.shadow = look.shadow.clone();
    object.glow = look.glow.clone();
    if Backdrop::blends(&object.kind) {
        object.backdrop = look.backdrop;
    }
    match &mut object.kind {
        ObjectKind::Text {
            text,
            style,
            runs,
            point_text,
            ..
        } => {
            if let Some(src) = &look.text_style {
                let was_point_text = *point_text;
                *style = src.clone();
                paint_runs(text, runs, &look.run_extras);
                if was_point_text {
                    style.wrap = false;
                }
            } else if let Some(chart) = &look.chart_look {
                apply_chart_look_to_text(text, style, runs, chart);
            }
        }
        ObjectKind::Shape {
            shape,
            fill,
            fill_style,
            outline,
            text,
            reflection,
            soft_edge,
            effect_3d,
            ..
        } => {
            apply_effects(look, reflection, soft_edge, effect_3d);
            if let Some(src) = &look.fill {
                *fill = src.clone();
            }
            if let Some(src) = &look.fill_style {
                *fill_style = src.clone();
            }
            // Line shapes cannot carry an outline or text, so a look from
            // another shape leaves them out.
            if let Some(src) = &look.outline
                && shape_allows_text(*shape)
            {
                *outline = src.clone();
            }
            if let Some(t) = text.as_mut() {
                apply_look_to_shape_text(t, look);
            }
        }
        ObjectKind::Button {
            fill,
            fill_style,
            style,
            outline,
            reflection,
            soft_edge,
            effect_3d,
            ..
        } => {
            apply_effects(look, reflection, soft_edge, effect_3d);
            if let Some(src) = &look.button_outline {
                outline.clone_from(src);
            }
            if let Some(src) = &look.fill {
                *fill = src.clone();
            }
            if let Some(src) = &look.fill_style {
                *fill_style = src.clone();
            }
            if let Some(src) = &look.text_style {
                *style = Some(src.clone());
            } else if let Some(chart) = &look.chart_look {
                apply_chart_look_to_button(style, chart);
            } else if look.clear_button_style {
                *style = None;
            }
        }
        ObjectKind::Table { rows, .. } => {
            if let Some(chart) = &look.chart_look {
                apply_chart_look_to_table(rows, chart);
            }
        }
        ObjectKind::Image {
            reflection,
            soft_edge,
            effect_3d,
            ..
        } => {
            apply_effects(look, reflection, soft_edge, effect_3d);
        }
        ObjectKind::Path { path } => {
            if path.closed {
                if let Some(src) = &look.fill {
                    path.fill = Some(src.clone());
                }
                if let Some(src) = &look.fill_style {
                    path.fill_style = src.clone();
                }
            }
            if let Some(Some(src)) = &look.outline {
                path.outline = src.clone();
            }
            if let Some(t) = path.text.as_mut() {
                apply_look_to_shape_text(t, look);
            }
        }
        ObjectKind::Chart { .. } => {
            apply_look_to_chart(&mut object.kind, look);
        }
        _ => {}
    }
    if look.text_style.is_some()
        || look
            .chart_look
            .as_ref()
            .is_some_and(|c| c.font.as_ref().is_some_and(|f| !f.is_empty()))
    {
        super::text::refit_text_frame(object);
    }
    *object != before
}

pub(super) fn object_apply_style(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.apply_style";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let source_slide: String = req(C, p, "source_slide")?;
    let source: String = req(C, p, "source")?;
    let ids = object_or_objects_param(C, p)?;
    let look = {
        let slide = s.course.slide(&source_slide).ok_or_else(|| {
            EngineError::NotFound(format!("slide {source_slide:?} does not exist"))
        })?;
        let (object, _) = slide.object(&source).ok_or_else(|| {
            EngineError::NotFound(format!(
                "object {source:?} is not on slide {source_slide:?}"
            ))
        })?;
        look_of(object)
    };
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            if apply_look(object, &look) {
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

pub(super) fn object_set_opacity(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_opacity";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let opacity: f32 = req(C, p, "opacity")?;
    if !opacity.is_finite() {
        return Err(bad(C, "`opacity` must be finite"));
    }
    let opacity = coursecraft_course::clamp_opacity(opacity);
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            if (object.opacity - opacity).abs() > f32::EPSILON {
                object.opacity = opacity;
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "opacity": opacity, "changed": changed }))
}

/// `object.set_state_transition {slide, object|objects, ms}`: how long the object eases between
/// looks when its state, hover or press changes (0 = at once, at most 2000).
pub(super) fn object_set_state_transition(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_state_transition";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let ms: f64 = req(C, p, "ms")?;
    if !ms.is_finite() || ms < 0.0 {
        return Err(bad(C, "`ms` must be a number of milliseconds, 0 or more"));
    }
    let ms =
        coursecraft_course::clamp_state_transition_ms(ms.round().min(f64::from(u32::MAX)) as u32);
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            if object.state_transition_ms != ms {
                object.state_transition_ms = ms;
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "ms": ms, "changed": changed }))
}

pub(super) fn object_set_outline_join(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_outline_join";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let join: coursecraft_course::LineJoin = req(C, p, "join")?;
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            match &mut object.kind {
                ObjectKind::Shape {
                    outline: Some(outline),
                    ..
                } if outline.join != join => {
                    outline.join = join;
                    changed += 1;
                }
                ObjectKind::Path { path } if path.outline.join != join => {
                    path.outline.join = join;
                    changed += 1;
                }
                _ => {}
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "join": join, "changed": changed }))
}

pub(super) fn object_set_fill_style(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_fill_style";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let single = p.get("objects").is_none();
    let fill_style: Option<FillStyle> = opt(C, p, "fill_style")?;
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            let slot = match &mut object.kind {
                ObjectKind::Shape { fill_style, .. } | ObjectKind::Button { fill_style, .. } => {
                    Some(fill_style)
                }
                // Only a closed path has a fill.
                ObjectKind::Path { path } if path.closed => Some(&mut path.fill_style),
                _ => None,
            };
            let Some(slot) = slot else {
                if single {
                    return Err(bad(
                        C,
                        format!("object {id:?} is not a shape, button or closed path"),
                    ));
                }
                continue;
            };
            if *slot != fill_style {
                *slot = fill_style.clone();
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

/// `shape.change_kind`: give one or more shapes a different geometry in one undo step.
///
/// Fill, fill style, outline, effects (shadow, glow), text and the frame stay as they are;
/// the per-kind adjustment values go back to the new kind's defaults. A shape that holds
/// text cannot become a line kind (lines cannot carry text), and nothing changes then.
pub(super) fn shape_change_kind(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "shape.change_kind";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let kind: ShapeKind = req(C, p, "shape")?;
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            let ObjectKind::Shape { text, .. } = &object.kind else {
                return Err(bad(C, format!("object {id:?} is not a shape")));
            };
            if text.is_some() && !shape_allows_text(kind) {
                return Err(bad(
                    C,
                    format!("object {id:?} has text, and the new shape cannot hold text"),
                ));
            }
        }
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            if let ObjectKind::Shape { shape, adjust, .. } = &mut object.kind
                && *shape != kind
            {
                *shape = kind;
                adjust.clear();
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

pub(super) fn object_set_shadow(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_shadow";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let shadow: Option<Shadow> = opt(C, p, "shadow")?;
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            if object.shadow != shadow {
                object.shadow = shadow.clone();
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

pub(super) fn object_set_glow(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_glow";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let glow: Option<Glow> = opt(C, p, "glow")?;
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            if object.glow != glow {
                object.glow = glow.clone();
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

/// `object.set_backdrop`: the blend mode and backdrop blur, replaced together.
pub(super) fn object_set_backdrop(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_backdrop";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    // Validate blur before serde deserialisation, which clamps on file load.
    if let Some(Json::Object(map)) = obj(C, p)?.get("backdrop")
        && let Some(blur_val) = map.get("blur")
    {
        let valid = blur_val.as_f64().is_some_and(|v| {
            v.is_finite() && (0.0..=f64::from(coursecraft_course::MAX_BACKDROP_BLUR)).contains(&v)
        });
        if !valid {
            return Err(bad(
                C,
                format!(
                    "`backdrop.blur` must be 0..={}",
                    coursecraft_course::MAX_BACKDROP_BLUR
                ),
            ));
        }
    }
    let backdrop = opt::<Backdrop>(C, p, "backdrop")?.filter(|b| !b.is_none());
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            if let Some(b) = &backdrop {
                if !Backdrop::blends(&object.kind) {
                    return Err(bad(
                        C,
                        format!("object {id:?} is not a shape, button, text box, picture or icon"),
                    ));
                }
                if b.blur > 0.0 && !Backdrop::blurs(&object.kind) {
                    return Err(bad(
                        C,
                        format!("object {id:?} takes a blend mode but no backdrop blur"),
                    ));
                }
            }
            if object.backdrop != backdrop {
                object.backdrop = backdrop;
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

fn fit_picture_frame(frame: Rect, natural_w: Option<f32>, natural_h: Option<f32>) -> Rect {
    let (Some(nw), Some(nh)) = (natural_w, natural_h) else {
        return frame;
    };
    if !nw.is_finite() || !nh.is_finite() || nw <= 0.0 || nh <= 0.0 {
        return frame;
    }
    let fw = frame.w.max(1.0);
    let fh = frame.h.max(1.0);
    let img_aspect = nw / nh;
    let frame_aspect = fw / fh;
    let (w, h) = if img_aspect > frame_aspect {
        (fw, (fw / img_aspect).max(1.0))
    } else {
        ((fh * img_aspect).max(1.0), fh)
    };
    let cx = frame.x + frame.w * 0.5;
    let cy = frame.y + frame.h * 0.5;
    Rect {
        x: cx - w * 0.5,
        y: cy - h * 0.5,
        w,
        h,
    }
}

pub(super) fn object_replace_with_picture(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.replace_with_picture";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let src: String = req(C, p, "src")?;
    if src.trim().is_empty() {
        return Err(bad(C, "image src is empty"));
    }
    let natural_w: Option<f32> = opt(C, p, "natural_w")?;
    let natural_h: Option<f32> = opt(C, p, "natural_h")?;
    if natural_w.is_some_and(|w| !w.is_finite() || w <= 0.0)
        || natural_h.is_some_and(|h| !h.is_finite() || h <= 0.0)
    {
        return Err(bad(
            C,
            "natural_w and natural_h must be positive finite numbers",
        ));
    }
    let alt: Option<String> = opt(C, p, "alt")?;

    let (new_frame, lost_text, lost_states) = {
        let slide = slide_mut(s, &sid)?;
        let obj = find_object_mut(slide, &oid)?;
        if obj.locked {
            return Err(EngineError::Invalid(format!("object {oid:?} is locked")));
        }

        let (lost_text, new_outline, new_reflection, new_soft_edge, new_effect_3d) = match &obj.kind
        {
            ObjectKind::Shape {
                outline,
                text,
                reflection,
                soft_edge,
                effect_3d,
                ..
            } => (
                text.as_ref()
                    .is_some_and(|t| !t.text.is_empty() || !t.runs.is_empty()),
                outline.clone(),
                reflection.clone(),
                *soft_edge,
                effect_3d.clone(),
            ),
            ObjectKind::Icon { .. } => (false, None, None, None, None),
            ObjectKind::Text {
                text,
                runs,
                outline,
                ..
            } => (
                !text.is_empty() || !runs.is_empty(),
                outline.clone(),
                None,
                None,
                None,
            ),
            _ => {
                return Err(EngineError::Invalid(format!(
                    "object {oid:?} cannot be replaced with a picture"
                )));
            }
        };

        let resolved_alt = alt
            .filter(|a| !a.trim().is_empty())
            .or_else(|| obj.description.clone().filter(|d| !d.trim().is_empty()))
            .unwrap_or_else(|| obj.name.clone());

        let new_kind = ObjectKind::Image {
            src,
            alt: resolved_alt,
            crop: None,
            outline: new_outline,
            shape: None,
            adjust: None,
            reflection: new_reflection,
            soft_edge: new_soft_edge,
            effect_3d: new_effect_3d,
            zoomable: false,
            frame: None,
            compression: None,
        };
        let new_frame = fit_picture_frame(obj.frame, natural_w, natural_h);
        validate_object_frame(C, new_frame, &new_kind)?;

        let mut lost_states = Vec::new();
        for st in &mut obj.states {
            let had_unsupported = st.text.is_some()
                || st.runs.is_some()
                || st.paragraphs.is_some()
                || st.text_style.is_some()
                || st.autofit.is_some()
                || st.fill.is_some()
                || st.fill_style.is_some()
                || st.clear_fill_style;
            if had_unsupported {
                lost_states.push(st.name.clone());
            }
            st.text = None;
            st.runs = None;
            st.paragraphs = None;
            st.text_style = None;
            st.autofit = None;
            st.fill = None;
            st.fill_style = None;
            st.clear_fill_style = false;
        }

        obj.kind = new_kind;
        obj.set_frame_moving_states(new_frame);
        (new_frame, lost_text, lost_states)
    };

    clear_incompatible_place(&mut s.course, &sid, &oid);
    keep_valid(s, was_valid)?;
    Ok(json!({
        "id": oid,
        "frame": new_frame,
        "lost_text": lost_text,
        "lost_states": lost_states,
    }))
}

pub(super) fn object_set_drag(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_drag";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let drag: Option<coursecraft_course::DragSpec> = opt(C, p, "drag")?;
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            if object.drag != drag {
                object.drag = drag.clone();
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

pub(super) fn object_set_lottie(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_lottie";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let single = p.get("objects").is_none();
    let loop_playback: Option<bool> = opt(C, p, "loop")?;
    let autoplay: Option<bool> = opt(C, p, "autoplay")?;
    let speed: Option<f32> = opt(C, p, "speed")?;
    if speed.is_some_and(|speed| !speed.is_finite()) {
        return Err(bad(C, "`speed` must be finite"));
    }
    let speed = speed.map(coursecraft_course::clamp_lottie_speed);
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            let ObjectKind::Lottie {
                loop_playback: current_loop,
                autoplay: current_autoplay,
                speed: current_speed,
                ..
            } = &mut object.kind
            else {
                if single {
                    return Err(bad(C, format!("object {id:?} is not a Lottie object")));
                }
                continue;
            };
            let mut object_changed = false;
            if let Some(value) = loop_playback
                && *current_loop != value
            {
                *current_loop = value;
                object_changed = true;
            }
            if let Some(value) = autoplay
                && *current_autoplay != value
            {
                *current_autoplay = value;
                object_changed = true;
            }
            if let Some(value) = speed
                && (*current_speed - value).abs() > f32::EPSILON
            {
                *current_speed = value;
                object_changed = true;
            }
            if object_changed {
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

pub(super) fn object_set_web_source(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_web_source";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let single = p.get("objects").is_none();
    let mut source: WebSource = req(C, p, "source")?;
    if let WebSource::Url { url } = &mut source {
        let Some(clean) = coursecraft_course::normalize_web_url(url) else {
            return Err(bad(
                C,
                format!("web URL {url:?} must be an https:// address or iframe embed code"),
            ));
        };
        *url = clean;
    }
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            let ObjectKind::Web {
                source: current,
                trusted,
                ..
            } = &mut object.kind
            else {
                if single {
                    return Err(bad(C, format!("object {id:?} is not a web object")));
                }
                continue;
            };
            if *current != source {
                let same_folder = matches!(
                    (&*current, &source),
                    (
                        WebSource::Folder { path: old_path, .. },
                        WebSource::Folder { path: new_path, .. },
                    ) if old_path == new_path
                );
                *current = source.clone();
                if !same_folder {
                    *trusted = false;
                }
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

pub(super) fn object_set_web_trusted(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_web_trusted";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let single = p.get("objects").is_none();
    let value: bool = req(C, p, "trusted")?;
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            let ObjectKind::Web {
                source, trusted, ..
            } = &mut object.kind
            else {
                if single {
                    return Err(bad(C, format!("object {id:?} is not a web object")));
                }
                continue;
            };
            if matches!(source, WebSource::Url { .. }) {
                if single {
                    return Err(bad(
                        C,
                        format!(
                            "object {id:?} uses a URL source; trust applies only to folder web objects"
                        ),
                    ));
                }
                continue;
            }
            if *trusted != value {
                *trusted = value;
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

#[allow(clippy::cognitive_complexity)]
pub(super) fn object_set_input(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_input";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let single = p.get("objects").is_none();
    let patch = p
        .get("patch")
        .and_then(Json::as_object)
        .ok_or_else(|| bad(C, "`patch` must be an object"))?
        .clone();
    let parse = |key: &str| -> Result<Option<Json>> { Ok(patch.get(key).cloned()) };
    let mut changed = 0;
    // Radio groups whose options changed, with where each new option came from.
    let mut option_moves = Vec::new();
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            let mut next = object.kind.clone();
            match &mut next {
                ObjectKind::TextEntry {
                    variable,
                    placeholder,
                    multiline,
                    max_chars,
                } => {
                    if let Some(value) = parse("variable")? {
                        *variable = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.variable: {e}")))?;
                    }
                    if let Some(value) = parse("placeholder")? {
                        *placeholder = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.placeholder: {e}")))?;
                    }
                    if let Some(value) = parse("multiline")? {
                        *multiline = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.multiline: {e}")))?;
                    }
                    if let Some(value) = parse("max_chars")? {
                        *max_chars = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.max_chars: {e}")))?;
                    }
                }
                ObjectKind::Slider {
                    variable,
                    min,
                    max,
                    step,
                    orientation,
                    handle_size,
                } => {
                    if let Some(value) = parse("variable")? {
                        *variable = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.variable: {e}")))?;
                    }
                    if let Some(value) = parse("min")? {
                        *min = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.min: {e}")))?;
                    }
                    if let Some(value) = parse("max")? {
                        *max = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.max: {e}")))?;
                    }
                    if let Some(value) = parse("step")? {
                        *step = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.step: {e}")))?;
                    }
                    if let Some(value) = parse("orientation")? {
                        *orientation = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.orientation: {e}")))?;
                    }
                    if let Some(value) = parse("handle_size")? {
                        if value.is_null() {
                            *handle_size = None;
                        } else {
                            let raw: f32 = serde_json::from_value(value)
                                .map_err(|e| bad(C, format!("patch.handle_size: {e}")))?;
                            if !raw.is_finite() {
                                return Err(bad(C, "patch.handle_size must be finite"));
                            }
                            let clamped = coursecraft_course::clamp_slider_handle_size(raw);
                            *handle_size =
                                if (clamped - coursecraft_course::DEFAULT_SLIDER_HANDLE_SIZE).abs()
                                    <= f32::EPSILON
                                {
                                    None
                                } else {
                                    Some(clamped)
                                };
                        }
                    }
                }
                ObjectKind::Dial {
                    variable,
                    min,
                    max,
                    step,
                    start_angle,
                    end_angle,
                } => {
                    if let Some(value) = parse("variable")? {
                        *variable = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.variable: {e}")))?;
                    }
                    if let Some(value) = parse("min")? {
                        *min = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.min: {e}")))?;
                    }
                    if let Some(value) = parse("max")? {
                        *max = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.max: {e}")))?;
                    }
                    if let Some(value) = parse("step")? {
                        *step = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.step: {e}")))?;
                    }
                    if let Some(value) = parse("start_angle")? {
                        *start_angle = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.start_angle: {e}")))?;
                    }
                    if let Some(value) = parse("end_angle")? {
                        *end_angle = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.end_angle: {e}")))?;
                    }
                }
                ObjectKind::Checkbox { variable, label } => {
                    if let Some(value) = parse("variable")? {
                        *variable = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.variable: {e}")))?;
                    }
                    if let Some(value) = parse("label")? {
                        *label = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.label: {e}")))?;
                    }
                }
                ObjectKind::RadioGroup { variable, options } => {
                    if let Some(value) = parse("variable")? {
                        *variable = serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.variable: {e}")))?;
                    }
                    if let Some(value) = parse("options")? {
                        *options = serde_json::from_value::<Vec<RadioOption>>(value)
                            .map_err(|e| bad(C, format!("patch.options: {e}")))?;
                    }
                }
                _ => {
                    if single {
                        return Err(bad(C, format!("object {id:?} is not an input")));
                    }
                    continue;
                }
            }
            // Validate through the model's own repair and range rules.
            if let ObjectKind::Slider { min, max, .. } | ObjectKind::Dial { min, max, .. } =
                &mut next
            {
                *min = if min.is_finite() { *min } else { 0.0 };
                *max = if max.is_finite() { *max } else { 100.0 };
            }
            if let (
                ObjectKind::RadioGroup { options: old, .. },
                ObjectKind::RadioGroup { options: new, .. },
            ) = (&object.kind, &next)
                && old != new
            {
                // Values are unique in a playable course.
                let passes: [SameItem<RadioOption>; 2] = [|a, b| a == b, |a, b| a.value == b.value];
                option_moves.push((id.clone(), old.len(), item_origins(old, new, &passes)));
            }
            if object.kind != next {
                object.kind = next;
                changed += 1;
            }
        }
    }
    for (object, old_len, origins) in &option_moves {
        let moves = reordered(*old_len, origins, |i| {
            format!("/{sid}/object/{object}/options/{i}/label")
        });
        move_texts(&mut s.course, &moves);
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

pub(super) fn object_set_marker(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_marker";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let single = p.get("objects").is_none();
    let patch = p
        .get("patch")
        .and_then(Json::as_object)
        .ok_or_else(|| bad(C, "`patch` must be an object"))?
        .clone();
    let parse = |key: &str| -> Result<Option<Json>> { Ok(patch.get(key).cloned()) };
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            let mut next = object.kind.clone();
            let ObjectKind::Marker {
                title,
                body,
                runs,
                paragraphs,
                icon,
                color,
                label_width,
                label_side,
            } = &mut next
            else {
                if single {
                    return Err(bad(C, format!("object {id:?} is not a marker")));
                }
                continue;
            };
            if let Some(value) = parse("title")? {
                *title = text(
                    C,
                    serde_json::from_value(value)
                        .map_err(|e| bad(C, format!("patch.title: {e}")))?,
                    "patch.title",
                )?;
            }
            if let Some(value) = parse("body")? {
                *body = text(
                    C,
                    serde_json::from_value(value)
                        .map_err(|e| bad(C, format!("patch.body: {e}")))?,
                    "patch.body",
                )?;
                if patch.get("runs").is_none() {
                    runs.clear();
                }
            }
            if let Some(value) = parse("runs")? {
                *runs = serde_json::from_value(value)
                    .map_err(|e| bad(C, format!("patch.runs: {e}")))?;
            }
            if let Some(value) = parse("paragraphs")? {
                *paragraphs = serde_json::from_value(value)
                    .map_err(|e| bad(C, format!("patch.paragraphs: {e}")))?;
            }
            if let Some(value) = parse("icon")? {
                *icon = serde_json::from_value(value)
                    .map_err(|e| bad(C, format!("patch.icon: {e}")))?;
            }
            if let Some(value) = parse("label_width")? {
                *label_width = if value.is_null() {
                    None
                } else {
                    let range = f64::from(coursecraft_course::MIN_MARKER_LABEL_WIDTH)
                        ..=f64::from(coursecraft_course::MAX_MARKER_LABEL_WIDTH);
                    let width = value
                        .as_f64()
                        .filter(|width| range.contains(width))
                        .ok_or_else(|| {
                            bad(C, "patch.label_width must be 80–800 slide pixels or null")
                        })?;
                    Some(width as f32)
                };
            }
            if let Some(value) = parse("label_side")? {
                *label_side = serde_json::from_value(value)
                    .map_err(|e| bad(C, format!("patch.label_side: {e}")))?;
            }
            if let Some(value) = parse("color")? {
                *color = match value {
                    Json::Null => None,
                    _ => Some(
                        serde_json::from_value(value)
                            .map_err(|e| bad(C, format!("patch.color: {e}")))?,
                    ),
                };
            }
            if object.kind != next {
                object.kind = next;
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

pub(super) fn object_set_panel(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_panel";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let panel = match obj(C, p)?
        .get("panel")
        .ok_or_else(|| bad(C, "missing `panel`"))?
    {
        Json::Null => None,
        Json::String(id) => Some(id.clone()),
        _ => return Err(bad(C, "`panel` must be an id or null")),
    };
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let layer = slide
                .object(id)
                .map(|(_, layer)| layer.map(str::to_owned))
                .ok_or_else(|| {
                    EngineError::NotFound(format!("object {id:?} is not on slide {sid:?}"))
                })?;
            if let Some(panel_id) = panel.as_deref() {
                if panel_id == id {
                    return Err(bad(C, "an object cannot be inside itself"));
                }
                let target = slide.object(panel_id).map(|(object, layer)| {
                    (
                        matches!(object.kind, ObjectKind::ScrollPanel { .. }),
                        layer.map(str::to_owned),
                    )
                });
                match target {
                    None => {
                        return Err(EngineError::NotFound(format!(
                            "panel {panel_id:?} is not on slide {sid:?}"
                        )));
                    }
                    Some((false, _)) => {
                        return Err(bad(
                            C,
                            format!("object {panel_id:?} is not a scrolling panel"),
                        ));
                    }
                    Some((true, target_layer)) if target_layer != layer => {
                        return Err(bad(
                            C,
                            format!("panel {panel_id:?} is on a different layer"),
                        ));
                    }
                    Some((true, _)) => {}
                }
            }
            let object = find_object_mut(slide, id)?;
            if panel.is_some() && matches!(object.kind, ObjectKind::ScrollPanel { .. }) {
                return Err(bad(
                    C,
                    format!("scrolling panel {id:?} cannot be inside another panel"),
                ));
            }
            if object.panel != panel {
                object.panel = panel.clone();
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

pub(super) fn object_set_scroll_panel(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_scroll_panel";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let single = p.get("objects").is_none();
    let patch = p
        .get("patch")
        .and_then(Json::as_object)
        .ok_or_else(|| bad(C, "`patch` must be an object"))?
        .clone();
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            let mut next = object.kind.clone();
            let ObjectKind::ScrollPanel {
                content_height,
                bar,
            } = &mut next
            else {
                if single {
                    return Err(bad(C, format!("object {id:?} is not a scrolling panel")));
                }
                continue;
            };
            if let Some(value) = patch.get("content_height") {
                let value: f32 = serde_json::from_value(value.clone())
                    .map_err(|e| bad(C, format!("patch.content_height: {e}")))?;
                if !value.is_finite() {
                    return Err(bad(C, "patch.content_height must be finite"));
                }
                *content_height = coursecraft_course::safe_clamp(
                    value,
                    object.frame.h.max(0.0),
                    coursecraft_course::MAX_SCROLL_CONTENT_HEIGHT,
                );
            }
            if let Some(value) = patch.get("bar") {
                *bar = serde_json::from_value(value.clone())
                    .map_err(|e| bad(C, format!("patch.bar: {e}")))?;
            }
            if object.kind != next {
                object.kind = next;
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

pub(super) fn object_set_timer(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_timer";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let single = p.get("objects").is_none();
    let patch = p
        .get("patch")
        .and_then(Json::as_object)
        .ok_or_else(|| bad(C, "`patch` must be an object"))?
        .clone();
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            let mut next = object.kind.clone();
            let ObjectKind::Timer {
                duration_ms,
                format,
                autostart,
                style,
            } = &mut next
            else {
                if single {
                    return Err(bad(C, format!("object {id:?} is not a timer")));
                }
                continue;
            };
            if let Some(value) = patch.get("duration_ms") {
                let value: i64 = serde_json::from_value(value.clone())
                    .map_err(|e| bad(C, format!("patch.duration_ms: {e}")))?;
                *duration_ms =
                    value.clamp(1, i64::from(coursecraft_course::MAX_TIMER_DURATION_MS)) as u32;
            }
            if let Some(value) = patch.get("format") {
                *format = serde_json::from_value(value.clone())
                    .map_err(|e| bad(C, format!("patch.format: {e}")))?;
            }
            if let Some(value) = patch.get("autostart") {
                *autostart = serde_json::from_value(value.clone())
                    .map_err(|e| bad(C, format!("patch.autostart: {e}")))?;
            }
            if let Some(value) = patch.get("style") {
                *style = serde_json::from_value(value.clone())
                    .map_err(|e| bad(C, format!("patch.style: {e}")))?;
                if !style.size.is_finite() || style.size <= 0.0 {
                    style.size = coursecraft_course::TextStyle::default().size;
                }
            }
            if object.kind != next {
                object.kind = next;
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

pub(super) fn object_set_meter(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_meter";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let single = p.get("objects").is_none();
    let patch = p
        .get("patch")
        .and_then(Json::as_object)
        .ok_or_else(|| bad(C, "`patch` must be an object"))?
        .clone();
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            let mut next = object.kind.clone();
            let ObjectKind::ProgressMeter {
                variable,
                min,
                max,
                style,
                show_value,
            } = &mut next
            else {
                if single {
                    return Err(bad(C, format!("object {id:?} is not a progress meter")));
                }
                continue;
            };
            if let Some(value) = patch.get("variable") {
                *variable = serde_json::from_value(value.clone())
                    .map_err(|e| bad(C, format!("patch.variable: {e}")))?;
            }
            if let Some(value) = patch.get("min") {
                *min = serde_json::from_value(value.clone())
                    .map_err(|e| bad(C, format!("patch.min: {e}")))?;
            }
            if let Some(value) = patch.get("max") {
                *max = serde_json::from_value(value.clone())
                    .map_err(|e| bad(C, format!("patch.max: {e}")))?;
            }
            if let Some(value) = patch.get("style") {
                *style = serde_json::from_value(value.clone())
                    .map_err(|e| bad(C, format!("patch.style: {e}")))?;
            }
            if let Some(value) = patch.get("show_value") {
                *show_value = serde_json::from_value(value.clone())
                    .map_err(|e| bad(C, format!("patch.show_value: {e}")))?;
            }
            // Repair non-finite bounds the way loading does.
            *min = if min.is_finite() { *min } else { 0.0 };
            *max = if max.is_finite() { *max } else { 100.0 };
            if object.kind != next {
                object.kind = next;
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

pub(super) fn object_set_path(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_path";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let points: Vec<coursecraft_course::Point> = req(C, p, "points")?;
    if points.len() < coursecraft_course::PATH_MIN_POINTS
        || points.len() > coursecraft_course::PATH_MAX_POINTS
    {
        return Err(bad(
            C,
            format!(
                "`points` must have {} to {} entries",
                coursecraft_course::PATH_MIN_POINTS,
                coursecraft_course::PATH_MAX_POINTS
            ),
        ));
    }
    if points
        .iter()
        .any(|point| !point.x.is_finite() || !point.y.is_finite())
    {
        return Err(bad(C, "`points` must all be finite"));
    }
    let (frame, fractions) = coursecraft_course::path_frame_and_points(&points)
        .ok_or_else(|| bad(C, "`points` cannot form a path frame"))?;
    let params = obj(C, p)?;
    let start_present = params.contains_key("start_glue");
    let end_present = params.contains_key("end_glue");
    let start_glue: Option<Glue> = opt(C, p, "start_glue")?;
    let end_glue: Option<Glue> = opt(C, p, "end_glue")?;
    let object = find_object_mut(slide_mut(s, &sid)?, &oid)?;
    match &mut object.kind {
        ObjectKind::Path { path } => {
            path.points = fractions;
            if start_present {
                path.start_glue = start_glue;
            }
            if end_present {
                path.end_glue = end_glue;
            }
            if path.connector.is_none() {
                path.start_glue = None;
                path.end_glue = None;
            }
        }
        _ => return Err(bad(C, format!("object {oid:?} is not a path"))),
    }
    object.set_frame_moving_states(frame);
    super::spotlight::sync_frames(slide_mut(s, &sid)?);
    keep_valid(s, was_valid)?;
    Ok(json!({ "frame": frame }))
}

pub(super) fn object_set_hotspot(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_hotspot";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let next_shape: Option<HotspotObjectShape> = opt(C, p, "shape")?;
    let next_points: Option<Vec<PathPoint>> = opt(C, p, "points")?;
    let next_label = opt::<String>(C, p, "label")?
        .map(|l| text(C, l, "label"))
        .transpose()?;

    let object = find_object_mut(slide_mut(s, &sid)?, &oid)?;
    let ObjectKind::Hotspot {
        shape,
        points,
        label,
    } = &mut object.kind
    else {
        return Err(bad(C, format!("object {oid:?} is not a hotspot")));
    };

    let target_shape = next_shape.unwrap_or(*shape);
    if let Some(pts) = &next_points {
        match target_shape {
            HotspotObjectShape::Freeform => {
                if pts.len() < 3 || pts.len() > PATH_MAX_POINTS {
                    return Err(bad(
                        C,
                        format!("`points` must have 3..={PATH_MAX_POINTS} entries"),
                    ));
                }
                if pts.iter().any(|pt| !pt.is_valid()) {
                    return Err(bad(C, "`points` must be finite fractions within 0..=1"));
                }
            }
            HotspotObjectShape::Rect | HotspotObjectShape::Oval => {
                if !pts.is_empty() {
                    return Err(bad(C, "only freeform hotspots may have `points`"));
                }
            }
        }
    }

    *shape = target_shape;
    match target_shape {
        HotspotObjectShape::Rect | HotspotObjectShape::Oval => points.clear(),
        HotspotObjectShape::Freeform => {
            if let Some(pts) = next_points {
                *points = pts;
            } else if points.is_empty() {
                *points = vec![
                    PathPoint { x: 0.0, y: 0.0 },
                    PathPoint { x: 1.0, y: 0.0 },
                    PathPoint { x: 1.0, y: 1.0 },
                    PathPoint { x: 0.0, y: 1.0 },
                ];
            }
        }
    }
    if let Some(l) = next_label {
        *label = l;
    }

    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": true }))
}

pub(super) fn object_set_crop(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_crop";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let raw = obj(C, p)?
        .get("crop")
        .ok_or_else(|| bad(C, "missing `crop`"))?;
    let crop: Option<CropRect> = match raw {
        Json::Null => None,
        value => Some(
            serde_json::from_value(value.clone()).map_err(|e| bad(C, format!("`crop`: {e}")))?,
        ),
    };
    if let Some(rect) = crop {
        check_crop(rect)?;
    }
    // A crop that keeps the whole picture is stored as no crop, so it draws and
    // saves exactly like one.
    let crop = crop.filter(|rect| !rect.is_full());
    let frame: Option<Rect> = opt(C, p, "frame")?;
    if let Some(frame) = frame
        && (![frame.x, frame.y, frame.w, frame.h]
            .iter()
            .all(|v| v.is_finite())
            || frame.w < 0.0
            || frame.h < 0.0)
    {
        return Err(bad(C, "`frame` values must be finite and w/h non-negative"));
    }

    let object = find_object_mut(slide_mut(s, &sid)?, &oid)?;
    match &mut object.kind {
        ObjectKind::Image {
            crop: current_crop, ..
        } => *current_crop = crop,
        _ => return Err(bad(C, format!("object {oid:?} is not an image"))),
    }
    if let Some(frame) = frame {
        object.set_frame_moving_states(frame);
        super::spotlight::sync_frames(slide_mut(s, &sid)?);
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// Read the `effect_3d` parameter: sanitised, and an effect that changes nothing is stored as
/// none. The extrusion colour must be a valid colour.
fn effect_3d_param(c: &str, p: &Json) -> Result<Option<coursecraft_course::Effect3d>> {
    let Some(effect) = opt::<coursecraft_course::Effect3d>(c, p, "effect_3d")? else {
        return Ok(None);
    };
    if let Some(color) = &effect.depth_color
        && !color.is_valid()
    {
        return Err(bad(
            c,
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", color.0),
        ));
    }
    let effect = effect.sanitised();
    Ok((!effect.is_inert()).then_some(effect))
}

/// `image.set_style`: change the look of one or more pictures in one undo step.
///
/// Every field is optional: a missing field is left alone, `null` clears it.
/// `adjust` is brightness, contrast and recolour; `shape`, `outline`, `shadow`
/// and `glow` are the picture's mask, border and effects; `reflection` and `soft_edge`
/// (slide pixels, `0` clears) are its mirrored copy and feathered edge; `frame` is a
/// designer frame (`{kind, color?, accent?, thickness?}`). A neutral `adjust`
/// (all values zero, no recolour) is stored as no adjustment. `zoomable` turns Zoom
/// Picture on or off (`null` is off). `effect_3d` is the 3-D look (`{rot_x?, rot_y?, perspective?,
/// depth?, depth_color?, bevel?}`, `null` or an all-zero value clears it).
pub(super) fn image_set_style(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "image.set_style";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let params = obj(C, p)?;
    let has = |key: &str| params.contains_key(key);
    let adjust: Option<PictureAdjust> =
        opt::<PictureAdjust>(C, p, "adjust")?.map(|a| a.sanitised());
    let adjust = adjust.filter(|a| !a.is_identity());
    let shape: Option<ShapeKind> = opt(C, p, "shape")?;
    let outline: Option<Outline> = opt(C, p, "outline")?;
    let shadow: Option<Shadow> = opt(C, p, "shadow")?;
    let glow: Option<Glow> = opt(C, p, "glow")?;
    let reflection: Option<Reflection> =
        opt::<Reflection>(C, p, "reflection")?.map(|r| r.sanitised());
    let soft_edge: Option<f32> = opt::<f32>(C, p, "soft_edge")?
        .map(coursecraft_course::clamp_soft_edge)
        .filter(|w| *w > 0.0);
    let zoomable: Option<bool> = opt(C, p, "zoomable")?;
    let effect_3d = effect_3d_param(C, p)?;
    let set_effect_3d = has("effect_3d");
    let frame: Option<PictureFrame> = opt::<PictureFrame>(C, p, "frame")?.map(|f| f.sanitised());
    if let Some(frame) = &frame {
        for color in [&frame.color, &frame.accent].into_iter().flatten() {
            if !color.is_valid() {
                return Err(bad(
                    C,
                    format!("color {:?} is not #RRGGBB or #RRGGBBAA", color.0),
                ));
            }
        }
    }
    let set_frame = has("frame");
    let (set_adjust, set_shape, set_outline, set_shadow, set_glow, set_zoomable) = (
        has("adjust"),
        has("shape"),
        has("outline"),
        has("shadow"),
        has("glow"),
        has("zoomable"),
    );
    let (set_reflection, set_soft_edge) = (has("reflection"), has("soft_edge"));
    if !(set_adjust
        || set_shape
        || set_outline
        || set_shadow
        || set_glow
        || set_zoomable
        || set_reflection
        || set_soft_edge
        || set_effect_3d
        || set_frame)
    {
        return Err(bad(
            C,
            "give at least one of `adjust`, `shape`, `outline`, `shadow`, `glow`, `reflection`, `soft_edge`, `effect_3d`, `frame`, `zoomable`",
        ));
    }
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        // Check every object first, so a refusal changes nothing.
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            if !matches!(object.kind, ObjectKind::Image { .. }) {
                return Err(bad(C, format!("object {id:?} is not an image")));
            }
        }
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            let before = object.clone();
            if let ObjectKind::Image {
                adjust: current_adjust,
                shape: current_shape,
                outline: current_outline,
                reflection: current_reflection,
                soft_edge: current_soft_edge,
                effect_3d: current_effect_3d,
                zoomable: current_zoomable,
                frame: current_frame,
                ..
            } = &mut object.kind
            {
                if set_zoomable {
                    *current_zoomable = zoomable.unwrap_or(false);
                }
                if set_frame {
                    *current_frame = frame.clone();
                }
                if set_reflection {
                    *current_reflection = reflection.clone();
                }
                if set_soft_edge {
                    *current_soft_edge = soft_edge;
                }
                if set_effect_3d {
                    current_effect_3d.clone_from(&effect_3d);
                }
                if set_adjust {
                    *current_adjust = adjust.clone();
                }
                if set_shape {
                    *current_shape = shape;
                }
                if set_outline {
                    *current_outline = outline.clone();
                }
            }
            if set_shadow {
                object.shadow = shadow.clone();
            }
            if set_glow {
                object.glow = glow.clone();
            }
            if *object != before {
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

/// `object.set_effects`: set or clear the reflection and soft edge of shapes and buttons in
/// one undo step.
///
/// Every field is optional: a missing field is left alone, `null` clears it. `reflection` is
/// `{size?, opacity?, gap?, blur?}` and `soft_edge` a width in slide pixels (`0` clears), the
/// same values a picture takes in `image.set_style`. Pictures keep using `image.set_style`;
/// this command refuses them, and every other kind. `effect_3d` is the 3-D look
/// (`{rot_x?, rot_y?, perspective?, depth?, depth_color?, bevel?}`; `null` or an all-zero
/// value clears it), also the same as a picture's.
pub(super) fn object_set_effects(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_effects";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let params = obj(C, p)?;
    let (set_reflection, set_soft_edge, set_effect_3d) = (
        params.contains_key("reflection"),
        params.contains_key("soft_edge"),
        params.contains_key("effect_3d"),
    );
    if !(set_reflection || set_soft_edge || set_effect_3d) {
        return Err(bad(
            C,
            "give at least one of `reflection`, `soft_edge`, `effect_3d`",
        ));
    }
    let effect_3d = effect_3d_param(C, p)?;
    let reflection: Option<Reflection> =
        opt::<Reflection>(C, p, "reflection")?.map(|r| r.sanitised());
    let soft_edge: Option<f32> = opt::<f32>(C, p, "soft_edge")?
        .map(coursecraft_course::clamp_soft_edge)
        .filter(|w| *w > 0.0);
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        // Check every object first, so a refusal changes nothing.
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            match object.kind {
                ObjectKind::Shape { .. } | ObjectKind::Button { .. } => {}
                ObjectKind::Image { .. } => {
                    return Err(bad(
                        C,
                        format!("object {id:?} is a picture: use `image.set_style`"),
                    ));
                }
                _ => {
                    return Err(bad(C, format!("object {id:?} is not a shape or a button")));
                }
            }
        }
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            let before = object.clone();
            if let ObjectKind::Shape {
                reflection: current_reflection,
                soft_edge: current_soft_edge,
                effect_3d: current_effect_3d,
                ..
            }
            | ObjectKind::Button {
                reflection: current_reflection,
                soft_edge: current_soft_edge,
                effect_3d: current_effect_3d,
                ..
            } = &mut object.kind
            {
                if set_effect_3d {
                    current_effect_3d.clone_from(&effect_3d);
                }
                if set_reflection {
                    *current_reflection = reflection.clone();
                }
                if set_soft_edge {
                    *current_soft_edge = soft_edge;
                }
            }
            if *object != before {
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

/// `button.set_outline {slide, object|objects, outline}`: the button's border (the shape outline
/// type: `{color, width, dash?, dash_pattern?, join?, miter_limit?, cap?, gradient?}`), or `null` for none. Every
/// object must be a button or nothing changes. A per-state border goes through
/// `object.patch_state` (`outline` / `clear_outline`). One undo step; the same value is no step.
pub(super) fn button_set_outline(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "button.set_outline";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    if !obj(C, p)?.contains_key("outline") {
        return Err(bad(C, "give `outline` (an outline, or null for none)"));
    }
    let outline: Option<coursecraft_course::Outline> = opt(C, p, "outline")?;
    if let Some(outline) = &outline
        && (!outline.width.is_finite()
            || !(0.0..=coursecraft_course::MAX_OUTLINE_WIDTH).contains(&outline.width))
    {
        return Err(bad(C, "`outline.width` must be finite and within 0..=50"));
    }
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            if !matches!(object.kind, ObjectKind::Button { .. }) {
                return Err(bad(C, format!("object {id:?} is not a button")));
            }
        }
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            if let ObjectKind::Button { outline: slot, .. } = &mut object.kind
                && *slot != outline
            {
                slot.clone_from(&outline);
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

fn button_set_name(cmd: &str, value: &Json) -> Result<Option<String>> {
    let name = match value {
        Json::Null => None,
        Json::String(name) => {
            let name = text(cmd, name.trim().to_owned(), "button_set")?;
            if name.is_empty() {
                None
            } else if name.len() > coursecraft_course::BUTTON_SET_MAX_NAME {
                return Err(bad(
                    cmd,
                    format!(
                        "`button_set` is longer than {} bytes",
                        coursecraft_course::BUTTON_SET_MAX_NAME
                    ),
                ));
            } else {
                Some(name)
            }
        }
        _ => return Err(bad(cmd, "`button_set`: expected string or null")),
    };
    Ok(name)
}

/// Return whether anything changed and whether we added Selected.
fn apply_button_set(
    object: &mut Object,
    name: &Option<String>,
    theme: &coursecraft_course::Theme,
) -> (bool, bool) {
    let changed = object.button_set != *name;
    if changed {
        object.button_set.clone_from(name);
    }
    let add = name.is_some()
        && !object.states.iter().any(|st| st.name == "selected")
        && object.states.len() < coursecraft_course::MAX_STATES_PER_OBJECT;
    if add {
        object
            .states
            .push(coursecraft_course::default_selected_state(
                theme,
                &object.kind,
            ));
    }
    (changed || add, add)
}

/// `object.set_button_set {slide, object|objects, button_set}`: put the objects in the named
/// button set (radio behaviour, `docs/spec/triggers.md` > Button sets), or take them out with
/// `null` or an empty name. When joining a named set, any object lacking a `selected` state gets
/// a theme-derived `selected` state in the same undo step; leaving a set preserves any existing
/// `selected` state. One undo step; objects already in that state are skipped.
pub(super) fn object_set_button_set(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_button_set";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let value = obj(C, p)?
        .get("button_set")
        .ok_or_else(|| bad(C, "give `button_set` (a name, or null to leave the set)"))?;
    let name = button_set_name(C, value)?;
    let theme = s.course.theme.clone();
    let mut changed = 0;
    let mut added_selected = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            let (object_changed, added) = apply_button_set(object, &name, &theme);
            if added {
                added_selected += 1;
            }
            if object_changed {
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "button_set": name, "changed": changed, "added_selected": added_selected }))
}

/// Reject a crop that is not a positive, finite window inside the source picture.
fn check_crop(rect: CropRect) -> Result<()> {
    const C: &str = "object.set_crop";
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    if ![x, y, w, h].iter().all(|v| v.is_finite()) {
        return Err(bad(C, "`crop` values must be finite"));
    }
    if x < 0.0 || y < 0.0 || x > 1.0 || y > 1.0 || w > 1.0 || h > 1.0 {
        return Err(bad(C, "`crop` x, y, w and h must be fractions in 0..=1"));
    }
    if w <= 0.0 || h <= 0.0 {
        return Err(bad(C, "`crop` w and h must be greater than 0"));
    }
    if x + w > 1.000_001 || y + h > 1.000_001 {
        return Err(bad(
            C,
            "`crop` must lie inside the source (x + w, y + h <= 1)",
        ));
    }
    Ok(())
}

pub(super) fn object_set_captions(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_captions";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let value = obj(C, p)?
        .get("captions")
        .ok_or_else(|| bad(C, "missing `captions`"))?;
    let captions = match value {
        Json::Null => None,
        Json::String(path) => {
            let path = text(C, path.clone(), "captions")?;
            if path.trim().is_empty() {
                None
            } else {
                Some(path)
            }
        }
        _ => return Err(bad(C, "`captions`: expected string or null")),
    };
    let language: Option<String> = opt(C, p, "language")?;
    let name: Option<String> = opt(C, p, "name")?;
    if language.is_none() && name.is_some() {
        return Err(bad(C, "`name` belongs to captions in another `language`"));
    }

    let main_language = s.course.main_language().to_owned();

    // Find and replace reaches the captions of templates too.
    let slide = if s.course.slide(&sid).is_none()
        && let Some(template) = s.course.templates.iter_mut().find(|t| t.id == sid)
    {
        template
    } else {
        slide_mut(s, &sid)?
    };
    let object = find_object_mut(slide, &oid)?;
    match &mut object.kind {
        ObjectKind::Audio {
            captions: current,
            caption_tracks,
            ..
        }
        | ObjectKind::Video {
            captions: current,
            caption_tracks,
            ..
        } => match language {
            Some(language) => {
                set_caption_track(caption_tracks, &main_language, language, captions, name)?;
            }
            None => *current = captions,
        },
        _ => {
            return Err(bad(C, format!("object {oid:?} is not audio or video")));
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

fn main_language_track(cmd: &str, language: &str) -> EngineError {
    bad(
        cmd,
        format!(
            "{language} is the language of the course (English when none is set): the clip's \
             first captions are in it. Set the course language if it is another one"
        ),
    )
}

/// Refuse a new kind that adds a caption track in the language of the course. One the object
/// has already, from a file, stays.
fn refuse_main_language_track(
    cmd: &str,
    course: &coursecraft_course::Course,
    (slide, object): (&str, &str),
    kind: &ObjectKind,
) -> Result<()> {
    let main = course.main_language();
    let found = |kind: &ObjectKind| {
        let mut tracks = kind.caption_tracks().iter();
        tracks
            .find(|track| coursecraft_course::same_language_tag(&track.language, main))
            .map(|track| track.language.clone())
    };
    let Some(language) = found(kind) else {
        return Ok(());
    };
    let had = course
        .slide(slide)
        .and_then(|slide| slide.object(object))
        .is_some_and(|(object, _)| found(&object.kind).is_some());
    if had {
        Ok(())
    } else {
        Err(main_language_track(cmd, &language))
    }
}

/// Set, replace or (without a file) take away the captions of a clip in one more language.
fn set_caption_track(
    tracks: &mut Vec<CaptionTrack>,
    main_language: &str,
    language: String,
    src: Option<String>,
    name: Option<String>,
) -> Result<()> {
    const C: &str = "object.set_captions";
    if !is_language_tag_valid(&language) {
        return Err(bad(
            C,
            "`language` must be a language tag such as fr or pt-BR",
        ));
    }
    let at = tracks
        .iter()
        .position(|track| track.language.eq_ignore_ascii_case(&language));
    let Some(src) = src else {
        if let Some(at) = at {
            tracks.remove(at);
        }
        return Ok(());
    };
    if let Some(track) = at.and_then(|at| tracks.get_mut(at)) {
        track.src = src;
        if let Some(name) = name {
            track.name = name.trim().to_owned();
        }
        return Ok(());
    }
    if coursecraft_course::same_language_tag(&language, main_language) {
        return Err(main_language_track(C, &language));
    }
    if tracks.len() >= MAX_CAPTION_TRACKS {
        return Err(bad(
            C,
            format!("a clip can have {MAX_CAPTION_TRACKS} caption languages beside its first"),
        ));
    }
    tracks.push(CaptionTrack {
        src,
        language,
        name: name.unwrap_or_default().trim().to_owned(),
    });
    Ok(())
}

/// The retimed files `media.apply_edits` names for the further caption languages, one for
/// each, in order.
fn parse_retimed_tracks(cmd: &str, p: &Json) -> Result<Option<Vec<String>>> {
    let files: Option<Vec<String>> = opt(cmd, p, "caption_tracks")?;
    if files
        .iter()
        .flatten()
        .any(|file| !is_safe_media_path(file) || file.trim().is_empty())
    {
        return Err(bad(
            cmd,
            "`caption_tracks` must be non-empty safe relative media paths",
        ));
    }
    Ok(files)
}

fn parse_fade_ms(cmd: &str, p: &Json, field: &str) -> Result<Option<u64>> {
    let val: Option<u64> = opt(cmd, p, field)?;
    if let Some(ms) = val
        && ms > coursecraft_course::MAX_TRIM_MS
    {
        return Err(bad(
            cmd,
            format!(
                "`{field}` must be at most {}",
                coursecraft_course::MAX_TRIM_MS
            ),
        ));
    }
    Ok(val)
}

fn parse_media_rate(cmd: &str, p: &Json) -> Result<Option<f32>> {
    use coursecraft_course::{MAX_MEDIA_RATE, MIN_MEDIA_RATE};
    let rate: Option<f32> = opt(cmd, p, "rate")?;
    if rate.is_some_and(|rate| !(MIN_MEDIA_RATE..=MAX_MEDIA_RATE).contains(&rate)) {
        return Err(bad(
            cmd,
            format!("`rate` must be within {MIN_MEDIA_RATE}..={MAX_MEDIA_RATE}"),
        ));
    }
    Ok(rate)
}

/// Give a sound or video the playback rate `next`. A bar that ended with the clip still
/// does, when the length of the file (`file_ms`) or of the clip is known. Returns whether
/// the rate changed.
fn set_media_rate(object: &mut Object, next: f32, file_ms: Option<u64>) -> bool {
    let before = object.clip_map(file_ms);
    let (ObjectKind::Audio { rate, .. } | ObjectKind::Video { rate, .. }) = &mut object.kind else {
        return false;
    };
    if (*rate - next).abs() <= f32::EPSILON {
        return false;
    }
    *rate = next;
    let after = object.clip_map(file_ms);
    object.timing.end_ms = followed_bar_end(
        object.timing,
        before.and_then(|map| map.clip_length_ms()),
        after.and_then(|map| map.clip_length_ms()),
    );
    true
}

fn parse_trim_opt(cmd: &str, p: &Json) -> Result<Option<Option<Trim>>> {
    match obj(cmd, p)?.get("trim") {
        None => Ok(None),
        Some(Json::Null) => Ok(Some(None)),
        Some(value) => {
            let trim: Trim = serde_json::from_value(value.clone())
                .map_err(|e| bad(cmd, format!("`trim`: {e}")))?;
            if trim.start_ms > coursecraft_course::MAX_TRIM_MS {
                return Err(bad(
                    cmd,
                    format!(
                        "`trim.start_ms` must be at most {}",
                        coursecraft_course::MAX_TRIM_MS
                    ),
                ));
            }
            if let Some(end_ms) = trim.end_ms {
                if end_ms > coursecraft_course::MAX_TRIM_MS {
                    return Err(bad(
                        cmd,
                        format!(
                            "`trim.end_ms` must be at most {}",
                            coursecraft_course::MAX_TRIM_MS
                        ),
                    ));
                }
                if end_ms <= trim.start_ms {
                    return Err(bad(cmd, "`trim.end_ms` must be after `trim.start_ms`"));
                }
            }
            Ok(Some(Some(trim)))
        }
    }
}

fn parse_compression_opt(cmd: &str, p: &Json) -> Result<Option<Option<MediaCompression>>> {
    match obj(cmd, p)?.get("compression") {
        None => Ok(None),
        Some(Json::Null) => Ok(Some(None)),
        Some(Json::String(val)) => match val.as_str() {
            "course" => Ok(Some(None)),
            "original" => Ok(Some(Some(MediaCompression::Original))),
            "high" => Ok(Some(Some(MediaCompression::High))),
            "standard" => Ok(Some(Some(MediaCompression::Standard))),
            "light" => Ok(Some(Some(MediaCompression::Light))),
            _ => Err(bad(
                cmd,
                "`compression` must be \"course\", \"original\", \"high\", \"standard\", \"light\", or null",
            )),
        },
        Some(_) => Err(bad(
            cmd,
            "`compression` must be \"course\", \"original\", \"high\", \"standard\", \"light\", or null",
        )),
    }
}

fn parse_video_controls_opt(cmd: &str, p: &Json) -> Result<Option<VideoControls>> {
    match obj(cmd, p)?.get("controls") {
        None => Ok(None),
        Some(Json::String(val)) => match val.as_str() {
            "none" => Ok(Some(VideoControls::None)),
            "on_hover" => Ok(Some(VideoControls::OnHover)),
            "always" => Ok(Some(VideoControls::Always)),
            _ => Err(bad(
                cmd,
                "`controls` must be \"none\", \"on_hover\", or \"always\"",
            )),
        },
        Some(_) => Err(bad(
            cmd,
            "`controls` must be \"none\", \"on_hover\", or \"always\"",
        )),
    }
}

/// Cue counts for a replaced media file: how many cue points are kept
/// with it and, when the new file's length is known, how many of them
/// sit past its end (a cue exactly at the end is not past it).
fn cue_replacement_counts(
    cues: &[coursecraft_course::Cue],
    new_file_ms: Option<u64>,
) -> (usize, Option<usize>) {
    let past_end = new_file_ms.map(|file_ms| {
        #[allow(clippy::cast_precision_loss)]
        let new_file = file_ms as f64;
        cues.iter().filter(|cue| cue.at_ms > new_file).count()
    });
    (cues.len(), past_end)
}

/// The replacement report `object.update` returns when a media file was
/// replaced: what was cleared with the old file and, for cue points
/// kept with the new one, how many were kept and how many sit past its
/// end. `None` when nothing was replaced.
fn media_replacement_report(
    cleared_cuts: usize,
    cleared_splits: usize,
    kept_cues: Option<usize>,
    cues_past_end: Option<usize>,
) -> Option<Json> {
    if cleared_cuts == 0 && cleared_splits == 0 && kept_cues.is_none() {
        return None;
    }
    let mut result = serde_json::Map::new();
    result.insert("cleared_cuts".to_owned(), json!(cleared_cuts));
    result.insert("cleared_splits".to_owned(), json!(cleared_splits));
    if let Some(kept) = kept_cues {
        result.insert("kept_cues".to_owned(), json!(kept));
    }
    if let Some(past_end) = cues_past_end {
        result.insert("cues_past_end".to_owned(), json!(past_end));
    }
    Some(Json::Object(result))
}

pub(super) fn object_set_media(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.set_media";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let volume: Option<f32> = opt(C, p, "volume")?;
    if let Some(volume) = volume
        && (!volume.is_finite() || !(0.0..=1.0).contains(&volume))
    {
        return Err(bad(C, "`volume` must be finite and within 0..=1"));
    }
    let trim = parse_trim_opt(C, p)?;
    // Length of the file `src` points at, when the caller knows it: used
    // only to report cue points past its end when the file is replaced.
    let file_duration_ms = parse_file_ms(C, p)?;
    let compression = parse_compression_opt(C, p)?;
    let new_window: Option<bool> = opt(C, p, "new_window")?;
    let has_new_window = obj(C, p)?.contains_key("new_window");
    let controls = parse_video_controls_opt(C, p)?;
    let fade_in_ms = parse_fade_ms(C, p, "fade_in_ms")?;
    let fade_out_ms = parse_fade_ms(C, p, "fade_out_ms")?;
    let loop_playback: Option<bool> = opt(C, p, "loop")?;
    let has_loop = obj(C, p)?.contains_key("loop");
    let rate = parse_media_rate(C, p)?;
    let autoplay: Option<bool> = opt(C, p, "autoplay")?;
    let new_src: Option<String> = opt(C, p, "src")?;
    let new_src = match new_src {
        Some(next) => {
            let next = text(C, next, "src")?;
            if next.trim().is_empty() {
                return Err(bad(C, "`src` must not be empty"));
            }
            if !is_safe_media_path(&next) && !media_src_is_remote(&next) {
                return Err(bad(
                    C,
                    "`src` must be a safe relative media path or a remote http(s) URL",
                ));
            }
            Some(next)
        }
        None => None,
    };

    let mut changed = 0;
    let mut cleared_cuts = 0usize;
    let mut cleared_splits = 0usize;
    let mut kept_cues: Option<usize> = None;
    let mut cues_past_end: Option<usize> = None;
    {
        let slide = slide_mut(s, &sid)?;
        let object = find_object_mut(slide, &oid)?;
        if let ObjectKind::Image {
            compression: current_compression,
            ..
        } = &mut object.kind
        {
            if volume.is_some() {
                return Err(bad(C, "`volume` is not supported on image objects"));
            }
            if trim.is_some() {
                return Err(bad(C, "`trim` is not supported on image objects"));
            }
            if has_new_window {
                return Err(bad(C, "`new_window` is not supported on image objects"));
            }
            if controls.is_some() {
                return Err(bad(C, "`controls` is only supported on video objects"));
            }
            if fade_in_ms.is_some() {
                return Err(bad(C, "`fade_in_ms` is not supported on image objects"));
            }
            if fade_out_ms.is_some() {
                return Err(bad(C, "`fade_out_ms` is not supported on image objects"));
            }
            if has_loop {
                return Err(bad(C, "`loop` is not supported on image objects"));
            }
            if rate.is_some() {
                return Err(bad(C, "`rate` is not supported on image objects"));
            }
            if autoplay.is_some() {
                return Err(bad(C, "`autoplay` is not supported on image objects"));
            }
            if new_src.is_some() {
                return Err(bad(C, "`src` is not supported on image objects"));
            }
            if let Some(compression) = compression
                && *current_compression != compression
            {
                *current_compression = compression;
                changed += 1;
            }
        } else {
            // What a narration was made from belongs to its file.
            if let ObjectKind::Audio { src, narration, .. } = &mut object.kind
                && new_src.as_ref().is_some_and(|next| next != src)
            {
                *narration = None;
            }
            let (
                current_volume,
                current_trim,
                current_compression,
                current_new_window,
                current_controls,
                current_fade_in,
                current_fade_out,
                current_loop,
                current_autoplay,
                current_src,
                current_cuts,
                current_splits,
                current_cues,
            ) = match &mut object.kind {
                ObjectKind::Audio {
                    src,
                    volume,
                    trim,
                    cuts,
                    splits,
                    compression,
                    fade_in_ms,
                    fade_out_ms,
                    loop_playback,
                    autoplay,
                    ..
                } => {
                    if has_new_window {
                        return Err(bad(C, "`new_window` is only supported on video objects"));
                    }
                    if controls.is_some() {
                        return Err(bad(C, "`controls` is only supported on video objects"));
                    }
                    (
                        volume,
                        trim,
                        compression,
                        None,
                        None,
                        fade_in_ms,
                        fade_out_ms,
                        Some(loop_playback),
                        autoplay,
                        src,
                        cuts,
                        splits,
                        None,
                    )
                }
                ObjectKind::Video {
                    src,
                    volume,
                    trim,
                    cuts,
                    splits,
                    cues,
                    compression,
                    new_window,
                    controls,
                    fade_in_ms,
                    fade_out_ms,
                    loop_playback,
                    autoplay,
                    ..
                } => (
                    volume,
                    trim,
                    compression,
                    Some(new_window),
                    Some(controls),
                    fade_in_ms,
                    fade_out_ms,
                    Some(loop_playback),
                    autoplay,
                    src,
                    cuts,
                    splits,
                    Some(cues),
                ),
                _ => {
                    return Err(EngineError::Invalid(format!(
                        "object {oid:?} is not image, audio or video"
                    )));
                }
            };
            // A new media file cannot keep the cuts, split points or trim
            // that belong to the old one. A `trim` passed in the same call
            // is applied below, after this clearing. Cue points, captions
            // and the poster stay: authors usually replace a clip with a
            // corrected version of it, so the counts are reported instead
            // (`cues_past_end` when the new length is known) for the
            // caller to surface.
            if let Some(next_src) = &new_src
                && *current_src != *next_src
            {
                *current_src = next_src.clone();
                changed += 1;
                cleared_cuts = current_cuts.len();
                cleared_splits = current_splits.len();
                current_cuts.clear();
                current_splits.clear();
                let current_slice: &[coursecraft_course::Cue] =
                    current_cues.map_or(&[][..], |cues| cues.as_slice());
                let (kept, past_end) = cue_replacement_counts(current_slice, file_duration_ms);
                kept_cues = Some(kept);
                cues_past_end = past_end;
                if current_trim.is_some() {
                    *current_trim = None;
                    changed += 1;
                }
            }
            if let Some(volume) = volume
                && (*current_volume - volume).abs() > f32::EPSILON
            {
                *current_volume = volume;
                changed += 1;
            }
            if let Some(trim) = trim
                && *current_trim != trim
            {
                *current_trim = trim;
                changed += 1;
            }
            if let Some(compression) = compression
                && *current_compression != compression
            {
                *current_compression = compression;
                changed += 1;
            }
            if has_new_window && let Some(current_new_window) = current_new_window {
                let next = new_window.unwrap_or(false);
                if *current_new_window != next {
                    *current_new_window = next;
                    changed += 1;
                }
            }
            if let Some(next) = controls
                && let Some(current_controls) = current_controls
                && *current_controls != next
            {
                *current_controls = next;
                changed += 1;
            }
            if let Some(next) = fade_in_ms
                && *current_fade_in != next
            {
                *current_fade_in = next;
                changed += 1;
            }
            if let Some(next) = fade_out_ms
                && *current_fade_out != next
            {
                *current_fade_out = next;
                changed += 1;
            }
            if has_loop && let Some(current_loop) = current_loop {
                let next = loop_playback.unwrap_or(false);
                if *current_loop != next {
                    *current_loop = next;
                    changed += 1;
                }
            }
            if let Some(next) = autoplay
                && *current_autoplay != next
            {
                *current_autoplay = next;
                changed += 1;
            }
            if let Some(rate) = rate
                && set_media_rate(object, rate, file_duration_ms)
            {
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    let mut result = json!({ "changed": changed });
    if cleared_cuts > 0
        && let Some(map) = result.as_object_mut()
    {
        map.insert("cleared_cuts".to_owned(), json!(cleared_cuts));
    }
    if cleared_splits > 0
        && let Some(map) = result.as_object_mut()
    {
        map.insert("cleared_splits".to_owned(), json!(cleared_splits));
    }
    if let Some(kept) = kept_cues
        && let Some(map) = result.as_object_mut()
    {
        map.insert("kept_cues".to_owned(), json!(kept));
    }
    if let Some(past_end) = cues_past_end
        && let Some(map) = result.as_object_mut()
    {
        map.insert("cues_past_end".to_owned(), json!(past_end));
    }
    Ok(result)
}

pub(super) fn media_apply_edits(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "media.apply_edits";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let oid: String = req(C, p, "object")?;
    let new_src: String = req(C, p, "src")?;
    let new_src = text(C, new_src, "src")?;
    if new_src.trim().is_empty() || !is_safe_media_path(&new_src) {
        return Err(bad(C, "`src` must be a non-empty safe relative media path"));
    }
    let edits: Vec<MediaEdit> = req(C, p, "edits")?;
    let duration_ms: Option<u64> = opt(C, p, "duration_ms")?;
    let include_cuts: bool = opt(C, p, "include_cuts")?.unwrap_or(false);
    // `captions` names the retimed caption asset for the rendered file
    // (a new file, written by the caller); `null` detaches captions.
    // Absent leaves the clip's captions untouched, which the result
    // warns about when the edits move times.
    let captions_param: Option<Option<String>> = match p.get("captions") {
        None => None,
        Some(Json::Null) => Some(None),
        Some(Json::String(path)) => {
            let path = text(C, path.clone(), "captions")?;
            if path.trim().is_empty() {
                Some(None)
            } else if !is_safe_media_path(&path) {
                return Err(bad(
                    C,
                    "`captions` must be a non-empty safe relative media path",
                ));
            } else {
                Some(Some(path))
            }
        }
        Some(_) => {
            return Err(bad(C, "`captions`: expected string or null"));
        }
    };
    let track_files = parse_retimed_tracks(C, p)?;

    let (old_src, cleared_cuts, cleared_splits, removed_cues, had_captions) = {
        let slide = slide_mut(s, &sid)?;
        let object = find_object_mut(slide, &oid)?;
        let timing = object.timing;
        let rate = media_clip_state(object).map_or(1.0, |clip| clip.rate);
        let track_count = object.kind.caption_tracks().len();
        if track_files
            .as_ref()
            .is_some_and(|files| files.len() != track_count)
        {
            return Err(bad(
                C,
                format!("`caption_tracks` must name {track_count} files, one for each language"),
            ));
        }
        let (is_video, cur_src, cur_trim, cur_cuts, cur_splits, cur_captions, cur_cues) =
            match &mut object.kind {
                ObjectKind::Audio {
                    src,
                    trim,
                    cuts,
                    splits,
                    captions,
                    ..
                } => (false, src, trim, cuts, splits, captions, None),
                ObjectKind::Video {
                    src,
                    trim,
                    cuts,
                    splits,
                    captions,
                    cues,
                    ..
                } => (true, src, trim, cuts, splits, captions, Some(cues)),
                _ => {
                    return Err(EngineError::Invalid(format!(
                        "object {oid:?} is not audio or video"
                    )));
                }
            };
        // The rendered edits replace the file, so removed parts would come
        // back unless the caller has already applied them to the render.
        if !cur_cuts.is_empty() && !include_cuts {
            return Err(bad(
                C,
                format!(
                    "object {oid:?} has removed parts; apply them to the rendered edits and pass \"include_cuts\": true, or restore them first"
                ),
            ));
        }
        validate_media_edits(&edits, duration_ms, is_video).map_err(EngineError::Invalid)?;
        // The edit list is the truth about the new file: its times are
        // in the running clip over the original file, so cue points
        // move through the same map the renderer used, whatever the old
        // trim and removed parts were. A cue inside a part the edits
        // remove (or past the rendered end) is deleted, and triggers
        // naming it go with it in this same undo step, exactly as
        // when an author deletes that cue.
        let map = EditTimeMap::new(&edits, duration_ms);
        let before_len = ClipMap::new(*cur_trim, cur_cuts, duration_ms)
            .at_rate(rate)
            .clip_length_ms();
        let after_len = map.output_length_ms().and_then(|len| {
            ClipMap::new(None, &[], Some(len))
                .at_rate(rate)
                .clip_length_ms()
        });
        let structural = EditTimeMap::has_structural_edits(&edits);
        let mut removed_cue_ids: Vec<String> = Vec::new();
        if structural && let Some(cues) = cur_cues {
            let mut kept_cues: Vec<Cue> = Vec::with_capacity(cues.len());
            for cue in cues.drain(..) {
                match map.file_to_output_f64(cue.at_ms) {
                    Some(at_ms) => kept_cues.push(Cue { at_ms, ..cue }),
                    None => removed_cue_ids.push(cue.id),
                }
            }
            *cues = kept_cues;
        }
        let removed_cues = removed_cue_ids.len();
        let had_captions = (cur_captions.is_some() && captions_param.is_none())
            || (track_count > 0 && track_files.is_none());
        let cleared_cuts = cur_cuts.len();
        let cleared_splits = cur_splits.len();
        let old = std::mem::replace(cur_src, new_src.clone());
        *cur_trim = None;
        cur_cuts.clear();
        cur_splits.clear();
        if let Some(new_captions) = &captions_param {
            *cur_captions = new_captions.clone();
        }
        if let ObjectKind::Audio { caption_tracks, .. } | ObjectKind::Video { caption_tracks, .. } =
            &mut object.kind
        {
            for (track, file) in caption_tracks
                .iter_mut()
                .zip(track_files.into_iter().flatten())
            {
                track.src = file;
            }
        }
        object.timing.end_ms = followed_bar_end(timing, before_len, after_len);
        if !removed_cue_ids.is_empty() {
            let gone = |trigger: &Trigger| {
                matches!(
                    &trigger.when,
                    Event::CueReached { object, cue }
                        if object == &oid && removed_cue_ids.contains(cue)
                )
            };
            slide.triggers.retain(|trigger| !gone(trigger));
            for layer in &mut slide.layers {
                layer.triggers.retain(|trigger| !gone(trigger));
            }
        }
        (
            old,
            cleared_cuts,
            cleared_splits,
            removed_cues,
            had_captions,
        )
    };

    keep_valid(s, was_valid)?;
    let mut result = json!({ "old_src": old_src, "src": new_src });
    if cleared_cuts > 0
        && let Some(map) = result.as_object_mut()
    {
        map.insert("cleared_cuts".to_owned(), json!(cleared_cuts));
    }
    if cleared_splits > 0
        && let Some(map) = result.as_object_mut()
    {
        map.insert("cleared_splits".to_owned(), json!(cleared_splits));
    }
    if removed_cues > 0
        && let Some(map) = result.as_object_mut()
    {
        map.insert("removed_cues".to_owned(), json!(removed_cues));
    }
    if had_captions
        && EditTimeMap::has_structural_edits(&edits)
        && let Some(map) = result.as_object_mut()
    {
        map.insert(
            "warning".to_owned(),
            json!(
                "This clip has captions. They still have the old times, because no new caption file was passed; retime or replace the captions for the rendered file."
            ),
        );
    }
    Ok(result)
}

/// What fitting one clip to a shorter file changed.
#[derive(Debug, Default)]
struct FitToFileOutcome {
    dropped_cuts: usize,
    shortened_cuts: usize,
    cleared_trims: usize,
    clamped_trims: usize,
    dropped_splits: usize,
}

/// Fit one clip's trim, removed parts and split points to a file of
/// `file_ms` milliseconds: a removed part wholly past the end is
/// dropped, one crossing it is shortened to the end, a trim reaching
/// past it is clamped, and when fitting would leave nothing to play
/// (or only a sliver under the kept minimum) the trim and removed
/// parts are cleared. Split points past the end, or inside a removed
/// part that stays, go too. The result always validates against the
/// new length.
fn fit_clip_to_file(
    trim: Option<Trim>,
    cuts: &[MediaCut],
    splits: &[u64],
    file_ms: u64,
) -> (Option<Trim>, Vec<MediaCut>, Vec<u64>, FitToFileOutcome) {
    let mut outcome = FitToFileOutcome::default();
    let mut new_cuts: Vec<MediaCut> = Vec::new();
    for cut in normalized_cuts(cuts) {
        if cut.start_ms >= file_ms {
            outcome.dropped_cuts += 1;
        } else if cut.end_ms > file_ms {
            if file_ms.saturating_sub(cut.start_ms) < MIN_MEDIA_CUT_MS {
                outcome.dropped_cuts += 1;
            } else {
                new_cuts.push(MediaCut {
                    start_ms: cut.start_ms,
                    end_ms: file_ms,
                });
                outcome.shortened_cuts += 1;
            }
        } else {
            new_cuts.push(cut);
        }
    }
    let mut new_trim = trim;
    if let Some(current) = trim {
        if current.start_ms >= file_ms {
            // Nothing of the trimmed clip is left in the new file.
            outcome.dropped_cuts += new_cuts.len();
            new_cuts.clear();
            new_trim = None;
            outcome.cleared_trims += 1;
        } else if current.end_ms.is_some_and(|end| end > file_ms) {
            new_trim = Some(Trim {
                start_ms: current.start_ms,
                end_ms: Some(file_ms),
            });
            outcome.clamped_trims += 1;
        }
    }
    // Repair what fitting left behind: an empty kept set clears the
    // trim and removed parts, and a kept sliver under the minimum is
    // taken into the neighbouring removed part (or, when it is the
    // only kept part, the trim and removed parts are cleared).
    for _ in 0..=new_cuts.len().saturating_add(2) {
        let map = ClipMap::new(new_trim, &new_cuts, Some(file_ms));
        if map.kept_parts().is_empty() {
            if new_trim.is_some() {
                outcome.cleared_trims += 1;
            }
            outcome.dropped_cuts += new_cuts.len();
            new_trim = None;
            new_cuts.clear();
            break;
        }
        let Some(sliver) = map
            .kept_parts()
            .iter()
            .copied()
            .find(|part| part.len_ms().is_some_and(|len| len < MIN_MEDIA_KEPT_MS))
        else {
            break;
        };
        if new_cuts.is_empty() || map.kept_parts().len() < 2 {
            if new_trim.is_some() {
                outcome.cleared_trims += 1;
            }
            outcome.dropped_cuts += new_cuts.len();
            new_trim = None;
            new_cuts.clear();
            break;
        }
        let Some(sliver_end) = sliver.end_ms else {
            break;
        };
        if let Some(prev) = new_cuts
            .iter_mut()
            .find(|cut| cut.end_ms == sliver.start_ms)
        {
            prev.end_ms = sliver_end;
        } else if let Some(next) = new_cuts.iter_mut().find(|cut| cut.start_ms == sliver_end) {
            next.start_ms = sliver.start_ms;
        } else {
            break;
        }
    }
    new_cuts = normalized_cuts(&new_cuts);
    let mut new_splits: Vec<u64> = splits
        .iter()
        .copied()
        .filter(|split| {
            *split < file_ms
                && !new_cuts
                    .iter()
                    .any(|cut| cut.start_ms <= *split && *split < cut.end_ms)
        })
        .collect();
    new_splits.sort_unstable();
    new_splits.dedup();
    outcome.dropped_splits = splits.len().saturating_sub(new_splits.len());
    (new_trim, new_cuts, new_splits, outcome)
}

/// Fit every clip using `src` on one slide (base objects and layer
/// objects), adding up what changed.
#[allow(clippy::too_many_arguments)]
fn fit_slide_to_file(
    slide: &mut Slide,
    src: &str,
    file_ms: u64,
    totals: &mut FitToFileOutcome,
    clips: &mut Vec<Json>,
    adjusted_clips: &mut usize,
) {
    let slide_id = slide.id.clone();
    let mut visit_object = |object: &mut Object| {
        let (trim, cuts, splits) = match &object.kind {
            ObjectKind::Audio {
                src: current,
                trim,
                cuts,
                splits,
                ..
            }
            | ObjectKind::Video {
                src: current,
                trim,
                cuts,
                splits,
                ..
            } if *current == src => (*trim, cuts.clone(), splits.clone()),
            _ => return,
        };
        let (new_trim, new_cuts, new_splits, outcome) =
            fit_clip_to_file(trim, &cuts, &splits, file_ms);
        if new_trim == trim && new_cuts == cuts && new_splits == splits {
            return;
        }
        totals.dropped_cuts += outcome.dropped_cuts;
        totals.shortened_cuts += outcome.shortened_cuts;
        totals.cleared_trims += outcome.cleared_trims;
        totals.clamped_trims += outcome.clamped_trims;
        totals.dropped_splits += outcome.dropped_splits;
        *adjusted_clips += 1;
        clips.push(json!({ "slide": slide_id, "object": object.id }));
        match &mut object.kind {
            ObjectKind::Audio {
                trim, cuts, splits, ..
            }
            | ObjectKind::Video {
                trim, cuts, splits, ..
            } => {
                *trim = new_trim;
                *cuts = new_cuts;
                *splits = new_splits;
            }
            _ => {}
        }
    };
    for object in &mut slide.objects {
        visit_object(object);
    }
    for layer in &mut slide.layers {
        for object in &mut layer.objects {
            visit_object(object);
        }
    }
}

pub(super) fn media_fit_to_file(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "media.fit_to_file";
    let was_valid = s.is_playable();
    let src: String = req(C, p, "src")?;
    let src = text(C, src, "src")?;
    if src.trim().is_empty() || !is_safe_media_path(&src) {
        return Err(bad(C, "`src` must be a non-empty safe relative media path"));
    }
    let file_ms: u64 = req(C, p, "file_duration_ms")?;
    if file_ms > MAX_TRIM_MS {
        return Err(bad(
            C,
            format!("`file_duration_ms` must be at most {MAX_TRIM_MS}"),
        ));
    }

    let mut adjusted_clips = 0usize;
    let mut totals = FitToFileOutcome::default();
    let mut clips: Vec<Json> = Vec::new();
    for scene in &mut s.course.scenes {
        for slide in &mut scene.slides {
            fit_slide_to_file(
                slide,
                &src,
                file_ms,
                &mut totals,
                &mut clips,
                &mut adjusted_clips,
            );
        }
    }
    for slide in &mut s.course.masters {
        fit_slide_to_file(
            slide,
            &src,
            file_ms,
            &mut totals,
            &mut clips,
            &mut adjusted_clips,
        );
    }
    for bank in &mut s.course.banks {
        for slide in &mut bank.slides {
            fit_slide_to_file(
                slide,
                &src,
                file_ms,
                &mut totals,
                &mut clips,
                &mut adjusted_clips,
            );
        }
    }
    if adjusted_clips == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({
        "src": src,
        "file_duration_ms": file_ms,
        "changed": adjusted_clips > 0,
        "adjusted_clips": adjusted_clips,
        "dropped_cuts": totals.dropped_cuts,
        "shortened_cuts": totals.shortened_cuts,
        "cleared_trims": totals.cleared_trims,
        "clamped_trims": totals.clamped_trims,
        "dropped_splits": totals.dropped_splits,
        "clips": clips,
    }))
}

// ---------------------------------------------------------------------------
// Timeline cutting commands (M109 s2). Every time here is file time: a
// position in the original media file. Clip time (trim start is 0, removed
// parts take no time) is only ever reached through `ClipMap`.
// ---------------------------------------------------------------------------

/// Whether a media `src` is a remote `http`/`https` address.
fn media_src_is_remote(src: &str) -> bool {
    src.get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case("https://"))
        || src
            .get(..7)
            .is_some_and(|p| p.eq_ignore_ascii_case("http://"))
}

/// The trim, cuts and split points of one audio or video object, cloned so
/// a command can compute its edit before touching the course.
#[derive(Debug, Clone, PartialEq)]
struct MediaClipState {
    src: String,
    /// The author's playback rate: the clip's bar is as long as the clip sounds.
    rate: f32,
    trim: Option<Trim>,
    cuts: Vec<MediaCut>,
    splits: Vec<u64>,
}

fn media_clip_state(object: &Object) -> Option<MediaClipState> {
    match &object.kind {
        ObjectKind::Audio {
            src,
            trim,
            cuts,
            splits,
            rate,
            ..
        }
        | ObjectKind::Video {
            src,
            trim,
            cuts,
            splits,
            rate,
            ..
        } => Some(MediaClipState {
            src: src.clone(),
            rate: *rate,
            trim: *trim,
            cuts: cuts.clone(),
            splits: splits.clone(),
        }),
        _ => None,
    }
}

/// One timeline edit, fully computed before anything is applied.
struct MediaProposal {
    trim: Option<Trim>,
    cuts: Vec<MediaCut>,
    splits: Vec<u64>,
    extra: Vec<(&'static str, Json)>,
}

fn parse_file_ms(cmd: &str, p: &Json) -> Result<Option<u64>> {
    let value: Option<u64> = opt(cmd, p, "file_duration_ms")?;
    if value.is_some_and(|v| v > MAX_TRIM_MS) {
        return Err(bad(
            cmd,
            format!("`file_duration_ms` must be at most {MAX_TRIM_MS}"),
        ));
    }
    Ok(value)
}

fn parse_file_time(cmd: &str, p: &Json, key: &str) -> Result<u64> {
    let value: u64 = req(cmd, p, key)?;
    if value > MAX_TRIM_MS {
        return Err(bad(cmd, format!("`{key}` must be at most {MAX_TRIM_MS}")));
    }
    Ok(value)
}

fn parse_file_range(cmd: &str, p: &Json, file_ms: Option<u64>) -> Result<MediaCut> {
    let start_ms = parse_file_time(cmd, p, "start_ms")?;
    let end_ms = parse_file_time(cmd, p, "end_ms")?;
    if end_ms <= start_ms {
        return Err(bad(cmd, "`end_ms` must be after `start_ms`"));
    }
    if let Some(file_end) = file_ms
        && end_ms > file_end
    {
        return Err(bad(
            cmd,
            format!("`end_ms` ({end_ms}) is past the end of the file ({file_end} ms)"),
        ));
    }
    Ok(MediaCut { start_ms, end_ms })
}

/// Sorted cuts with overlapping or touching neighbours merged; empty or
/// reversed cuts dropped. Stored cuts arrive sorted, so this only repairs
/// a hand-edited course before range arithmetic runs on it.
fn normalized_cuts(cuts: &[MediaCut]) -> Vec<MediaCut> {
    let mut sorted: Vec<MediaCut> = cuts
        .iter()
        .copied()
        .filter(|cut| cut.end_ms > cut.start_ms)
        .collect();
    sorted.sort();
    let mut merged: Vec<MediaCut> = Vec::with_capacity(sorted.len());
    for cut in sorted {
        match merged.last_mut() {
            Some(last) if cut.start_ms <= last.end_ms => {
                if cut.end_ms > last.end_ms {
                    last.end_ms = cut.end_ms;
                }
            }
            _ => merged.push(cut),
        }
    }
    merged
}

/// The part of `range` that lies inside the trim window, through the map:
/// the effective removed part an author sees. `None` when the range removes
/// nothing inside the window.
fn clamped_to_window(range: MediaCut, map: &ClipMap) -> Option<MediaCut> {
    let start_ms = range.start_ms.max(map.window_start_ms());
    let end_ms = match map.window_end_ms() {
        Some(window_end_ms) => range.end_ms.min(window_end_ms),
        None => range.end_ms,
    };
    if start_ms < end_ms {
        Some(MediaCut { start_ms, end_ms })
    } else {
        None
    }
}

/// Refuse a cut (or changed cut) whose effective part inside the trim
/// window is shorter than the minimum. `media.set_trim` never calls this:
/// moving the trim may leave a short remainder of a stored cut at the
/// window edge, which stays stored unchanged and simply takes effect.
fn check_effective_cut_len(cmd: &str, clamped: MediaCut) -> Result<()> {
    if clamped.end_ms.saturating_sub(clamped.start_ms) < MIN_MEDIA_CUT_MS {
        return Err(bad(
            cmd,
            format!(
                "removed part [{} ms, {} ms) inside the trimmed clip is shorter than {MIN_MEDIA_CUT_MS} ms",
                clamped.start_ms, clamped.end_ms
            ),
        ));
    }
    Ok(())
}

/// Refuse an edit that would leave nothing to play, or a kept part shorter
/// than the minimum. Kept parts come from `ClipMap`, never from local
/// arithmetic on the ranges.
fn check_kept_parts(
    cmd: &str,
    trim: Option<Trim>,
    cuts: &[MediaCut],
    file_ms: Option<u64>,
    check_slivers: bool,
) -> Result<()> {
    let map = ClipMap::new(trim, cuts, file_ms);
    let window_non_empty = map
        .window_end_ms()
        .is_some_and(|end| end > map.window_start_ms());
    if map.kept_parts().is_empty() && window_non_empty {
        return Err(bad(
            cmd,
            "at least one part must stay: this would remove the whole clip",
        ));
    }
    if check_slivers {
        for part in map.kept_parts() {
            if let Some(len) = part.len_ms()
                && len < MIN_MEDIA_KEPT_MS
            {
                return Err(bad(
                    cmd,
                    format!(
                        "the kept part starting at {} ms would be only {len} ms; a kept part must be at least {MIN_MEDIA_KEPT_MS} ms",
                        part.start_ms
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// The clip's own bar end after an edit that changed the clip's length:
/// it follows only when it matched the clip's end before the edit (within
/// 50 ms); otherwise it stays as the author set it. Lengths are clip
/// times from `ClipMap`; the bar itself sits at the object's timing start.
fn followed_bar_end(timing: Timing, before_ms: Option<u64>, after_ms: Option<u64>) -> Option<u32> {
    let end_ms = timing.end_ms?;
    let (Some(before_ms), Some(after_ms)) = (before_ms, after_ms) else {
        return Some(end_ms);
    };
    if after_ms == 0 || after_ms == before_ms {
        return Some(end_ms);
    }
    let expected = u64::from(timing.start_ms).saturating_add(before_ms);
    if u64::from(end_ms).abs_diff(expected) > 50 {
        return Some(end_ms);
    }
    let new_end = u64::from(timing.start_ms)
        .saturating_add(after_ms)
        .min(u64::from(MAX_DURATION_MS));
    Some(u32::try_from(new_end).unwrap_or(u32::MAX))
}

/// Run one `media.*` timeline edit: resolve the object (on a slide, in a
/// layer or on a master, exactly as `object.set_media` does), refuse a
/// remote source, let `edit` compute the proposal, then apply it as one
/// undo step — or none at all when nothing changes.
fn run_media_timeline<F>(
    s: &mut Session,
    p: &Json,
    cmd: &'static str,
    file_ms: Option<u64>,
    edit: F,
) -> Result<Json>
where
    F: FnOnce(&MediaClipState) -> Result<MediaProposal>,
{
    let was_valid = s.is_playable();
    let sid: String = req(cmd, p, "slide")?;
    let oid: String = req(cmd, p, "object")?;

    let (state, timing) = {
        let slide = slide_mut(s, &sid)?;
        let object = find_object_mut(slide, &oid)?;
        let state = media_clip_state(object)
            .ok_or_else(|| EngineError::Invalid(format!("object {oid:?} is not audio or video")))?;
        (state, object.timing)
    };
    if media_src_is_remote(&state.src) {
        return Err(bad(cmd, "Add the file to the course to cut it."));
    }

    let clip_len = |trim, cuts: &[MediaCut]| {
        ClipMap::new(trim, cuts, file_ms)
            .at_rate(state.rate)
            .clip_length_ms()
    };
    let before_len = clip_len(state.trim, &state.cuts);
    let mut proposal = edit(&state)?;
    proposal.cuts.sort();
    proposal.splits.sort_unstable();
    let changed = proposal.trim != state.trim
        || proposal.cuts != state.cuts
        || proposal.splits != state.splits;
    let after_len = clip_len(proposal.trim, &proposal.cuts);

    if changed {
        let slide = slide_mut(s, &sid)?;
        let object = find_object_mut(slide, &oid)?;
        match &mut object.kind {
            ObjectKind::Audio {
                trim, cuts, splits, ..
            }
            | ObjectKind::Video {
                trim, cuts, splits, ..
            } => {
                *trim = proposal.trim;
                *cuts = proposal.cuts.clone();
                *splits = proposal.splits.clone();
            }
            _ => {
                return Err(EngineError::Invalid(format!(
                    "object {oid:?} is not audio or video"
                )));
            }
        }
        object.timing.end_ms = followed_bar_end(timing, before_len, after_len);
    } else {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;

    let mut result = serde_json::Map::new();
    result.insert("changed".to_owned(), Json::Bool(changed));
    result.insert(
        "trim".to_owned(),
        proposal.trim.map_or(Json::Null, |trim| json!(trim)),
    );
    result.insert("cuts".to_owned(), json!(proposal.cuts));
    result.insert("splits".to_owned(), json!(proposal.splits));
    result.insert(
        "clip_length_ms".to_owned(),
        after_len.map_or(Json::Null, |len| json!(len)),
    );
    for (key, value) in proposal.extra {
        result.insert(key.to_owned(), value);
    }
    Ok(Json::Object(result))
}

pub(super) fn media_split(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "media.split";
    let at_ms = parse_file_time(C, p, "at_ms")?;
    let file_ms = parse_file_ms(C, p)?;
    run_media_timeline(s, p, C, file_ms, |state| {
        if file_ms.is_some_and(|file_end| at_ms >= file_end) {
            return Err(bad(
                C,
                format!("split point {at_ms} ms is at or past the end of the file"),
            ));
        }
        let map = ClipMap::new(state.trim, &state.cuts, file_ms);
        if let Some(cut) = map.removed_at(at_ms) {
            return Err(bad(
                C,
                format!(
                    "split point {at_ms} ms is inside a removed part [{} ms, {} ms)",
                    cut.start_ms, cut.end_ms
                ),
            ));
        }
        if map.file_to_clip_ms(at_ms).is_none() {
            return Err(bad(
                C,
                format!("split point {at_ms} ms is outside the trimmed clip"),
            ));
        }
        let mut edges: Vec<u64> = vec![map.window_start_ms(), map.effective_start_ms()];
        if let Some(end) = map.window_end_ms() {
            edges.push(end);
        }
        if let Some(end) = map.effective_end_ms() {
            edges.push(end);
        }
        for cut in map.removed_parts() {
            edges.push(cut.start_ms);
            edges.push(cut.end_ms);
        }
        edges.extend(state.splits.iter().copied());
        for edge in &edges {
            if at_ms.abs_diff(*edge) < MIN_MEDIA_CUT_MS {
                return Err(bad(
                    C,
                    format!(
                        "split point {at_ms} ms is within {MIN_MEDIA_CUT_MS} ms of another edge ({edge} ms)"
                    ),
                ));
            }
        }
        if state.splits.len() >= MAX_MEDIA_SPLITS {
            return Err(bad(
                C,
                format!("at most {MAX_MEDIA_SPLITS} split points are allowed"),
            ));
        }
        let mut splits = state.splits.clone();
        splits.push(at_ms);
        Ok(MediaProposal {
            trim: state.trim,
            cuts: state.cuts.clone(),
            splits,
            extra: Vec::new(),
        })
    })
}

pub(super) fn media_join(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "media.join";
    let at_ms = parse_file_time(C, p, "at_ms")?;
    let file_ms = parse_file_ms(C, p)?;
    run_media_timeline(s, p, C, file_ms, |state| {
        if !state.splits.contains(&at_ms) {
            return Err(bad(C, format!("no split point at {at_ms} ms to remove")));
        }
        Ok(MediaProposal {
            trim: state.trim,
            cuts: state.cuts.clone(),
            splits: state
                .splits
                .iter()
                .copied()
                .filter(|split| *split != at_ms)
                .collect(),
            extra: Vec::new(),
        })
    })
}

pub(super) fn media_cut(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "media.cut";
    let file_ms = parse_file_ms(C, p)?;
    let range = parse_file_range(C, p, file_ms)?;
    if range.end_ms.saturating_sub(range.start_ms) < MIN_MEDIA_CUT_MS {
        return Err(bad(
            C,
            format!(
                "removed part [{} ms, {} ms) is shorter than {MIN_MEDIA_CUT_MS} ms",
                range.start_ms, range.end_ms
            ),
        ));
    }
    run_media_timeline(s, p, C, file_ms, |state| {
        let before = ClipMap::new(state.trim, &state.cuts, file_ms);
        // Store only the part inside the trim window, and refuse it when
        // that effective part is below the minimum, however long the
        // requested range was outside the window.
        let Some(clamped) = clamped_to_window(range, &before) else {
            return Err(bad(
                C,
                format!(
                    "removed part [{} ms, {} ms) is outside the trimmed clip; it removes nothing",
                    range.start_ms, range.end_ms
                ),
            ));
        };
        check_effective_cut_len(C, clamped)?;
        // Merge with every cut whose effective part the new range touches
        // or overlaps; the merged cut is stored inside the window.
        let mut start_ms = clamped.start_ms;
        let mut end_ms = clamped.end_ms;
        let mut cuts: Vec<MediaCut> = Vec::new();
        for cut in normalized_cuts(&state.cuts) {
            match clamped_to_window(cut, &before) {
                Some(effective) if effective.start_ms <= end_ms && start_ms <= effective.end_ms => {
                    start_ms = start_ms.min(effective.start_ms);
                    end_ms = end_ms.max(effective.end_ms);
                }
                _ => cuts.push(cut),
            }
        }
        if cuts.len() >= MAX_MEDIA_CUTS {
            return Err(bad(
                C,
                format!("at most {MAX_MEDIA_CUTS} removed parts are allowed"),
            ));
        }
        cuts.push(MediaCut { start_ms, end_ms });
        cuts.sort();
        // Split points inside the removed part go with it.
        let splits: Vec<u64> = state
            .splits
            .iter()
            .copied()
            .filter(|split| *split < start_ms || *split >= end_ms)
            .collect();
        let removed_splits = state.splits.len().saturating_sub(splits.len());
        check_kept_parts(C, state.trim, &cuts, file_ms, true)?;
        let mut extra = Vec::new();
        if removed_splits > 0 {
            extra.push(("removed_splits", json!(removed_splits)));
        }
        Ok(MediaProposal {
            trim: state.trim,
            cuts,
            splits,
            extra,
        })
    })
}

/// Absorb the slivers a restore can leave behind: a removed sliver under
/// 100 ms next to the restored range is restored as well, and a kept
/// sliver under 100 ms inside the restored range is removed again (by
/// extending the neighbouring removed part over it), instead of refusing
/// the restore. `range` grows as removed slivers are absorbed.
fn absorb_restore_slivers(
    trim: Option<Trim>,
    mut cuts: Vec<MediaCut>,
    file_ms: Option<u64>,
    range: &mut MediaCut,
) -> Vec<MediaCut> {
    for _ in 0..128 {
        let mut absorbed = false;
        // Removed slivers touching the restored range go back too.
        if let Some(pos) = cuts.iter().position(|cut| {
            cut.end_ms.saturating_sub(cut.start_ms) < MIN_MEDIA_CUT_MS
                && (cut.end_ms == range.start_ms || cut.start_ms == range.end_ms)
        }) {
            let sliver = cuts.remove(pos);
            if sliver.end_ms == range.start_ms {
                range.start_ms = sliver.start_ms;
            } else {
                range.end_ms = sliver.end_ms;
            }
            absorbed = true;
        }
        if absorbed {
            continue;
        }
        // Kept slivers inside the restored range are removed again.
        let map = ClipMap::new(trim, &cuts, file_ms);
        let kept = map.kept_parts();
        let Some(pos) = kept.iter().position(|part| {
            part.len_ms().is_some_and(|len| len < MIN_MEDIA_KEPT_MS)
                && part.start_ms < range.end_ms
                && range.start_ms < part.end_ms.unwrap_or(u64::MAX)
        }) else {
            break;
        };
        // The only kept part is never absorbed away.
        if kept.len() < 2 {
            break;
        }
        let part = kept[pos];
        let Some(part_end) = part.end_ms else {
            break;
        };
        let before = cuts.iter().position(|cut| cut.end_ms == part.start_ms);
        let after = cuts.iter().position(|cut| cut.start_ms == part_end);
        match (before, after) {
            (Some(b), Some(a)) if b < a => {
                let merged = MediaCut {
                    start_ms: cuts[b].start_ms,
                    end_ms: cuts[a].end_ms,
                };
                cuts.splice(b..=a, [merged]);
            }
            (Some(b), None) => cuts[b].end_ms = part_end,
            (None, Some(a)) => cuts[a].start_ms = part.start_ms,
            _ => break,
        }
    }
    cuts
}

pub(super) fn media_restore(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "media.restore";
    let file_ms = parse_file_ms(C, p)?;
    let range = parse_file_range(C, p, file_ms)?;
    run_media_timeline(s, p, C, file_ms, |state| {
        let mut restored = range;
        // A stored cut can reach outside the trim window (a course file
        // may hold one, and `media.set_trim` never rewrites stored cuts).
        // Restoring the visible part up to a window edge restores the
        // hidden rest of that stored cut too, instead of leaving it to
        // remove content again when the trim moves back out.
        let map = ClipMap::new(state.trim, &state.cuts, file_ms);
        let (asked_start, asked_end) = (range.start_ms, range.end_ms);
        for cut in normalized_cuts(&state.cuts) {
            if cut.end_ms <= asked_start || cut.start_ms >= asked_end {
                continue;
            }
            if asked_start <= map.window_start_ms() && cut.start_ms < map.window_start_ms() {
                restored.start_ms = restored.start_ms.min(cut.start_ms);
            }
            if let Some(window_end_ms) = map.window_end_ms()
                && asked_end >= window_end_ms
                && cut.end_ms > window_end_ms
            {
                restored.end_ms = restored.end_ms.max(cut.end_ms);
            }
        }
        let mut cuts: Vec<MediaCut> = Vec::new();
        for cut in normalized_cuts(&state.cuts) {
            if cut.end_ms <= restored.start_ms || cut.start_ms >= restored.end_ms {
                cuts.push(cut);
            } else {
                if cut.start_ms < restored.start_ms {
                    cuts.push(MediaCut {
                        start_ms: cut.start_ms,
                        end_ms: restored.start_ms,
                    });
                }
                if restored.end_ms < cut.end_ms {
                    cuts.push(MediaCut {
                        start_ms: restored.end_ms,
                        end_ms: cut.end_ms,
                    });
                }
            }
        }
        cuts = absorb_restore_slivers(state.trim, cuts, file_ms, &mut restored);
        if cuts.len() > MAX_MEDIA_CUTS {
            return Err(bad(
                C,
                format!(
                    "restoring would leave {} removed parts; at most {MAX_MEDIA_CUTS} are allowed",
                    cuts.len()
                ),
            ));
        }
        check_kept_parts(C, state.trim, &cuts, file_ms, false)?;
        Ok(MediaProposal {
            trim: state.trim,
            cuts,
            splits: state.splits.clone(),
            extra: Vec::new(),
        })
    })
}

pub(super) fn media_set_cut(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "media.set_cut";
    let file_ms = parse_file_ms(C, p)?;
    let index: u64 = req(C, p, "index")?;
    let range = parse_file_range(C, p, file_ms)?;
    if range.end_ms.saturating_sub(range.start_ms) < MIN_MEDIA_CUT_MS {
        return Err(bad(
            C,
            format!(
                "removed part [{} ms, {} ms) is shorter than {MIN_MEDIA_CUT_MS} ms",
                range.start_ms, range.end_ms
            ),
        ));
    }
    run_media_timeline(s, p, C, file_ms, |state| {
        // The index walks the merged list authors see: the map's removed
        // parts inside the trim window, never the raw stored cuts.
        let map = ClipMap::new(state.trim, &state.cuts, file_ms);
        let visible = map.removed_parts();
        let count = u64::try_from(visible.len()).unwrap_or(u64::MAX);
        if index >= count {
            return Err(bad(
                C,
                format!("cut index {index} is out of range ({} cuts)", visible.len()),
            ));
        }
        let at = usize::try_from(index).unwrap_or(usize::MAX);
        let Some(target) = visible.get(at).copied() else {
            return Err(bad(
                C,
                format!("cut index {index} is out of range ({} cuts)", visible.len()),
            ));
        };
        let Some(clamped) = clamped_to_window(range, &map) else {
            return Err(bad(
                C,
                format!(
                    "removed part [{} ms, {} ms) is outside the trimmed clip; it removes nothing",
                    range.start_ms, range.end_ms
                ),
            ));
        };
        check_effective_cut_len(C, clamped)?;
        if let Some(prev) = at.checked_sub(1).and_then(|prev| visible.get(prev))
            && clamped.start_ms < prev.end_ms
        {
            return Err(bad(
                C,
                format!(
                    "start_ms ({}) crosses the previous removed part, which ends at {} ms",
                    clamped.start_ms, prev.end_ms
                ),
            ));
        }
        if let Some(next) = visible.get(at.saturating_add(1))
            && clamped.end_ms > next.start_ms
        {
            return Err(bad(
                C,
                format!(
                    "end_ms ({}) crosses the next removed part, which starts at {} ms",
                    clamped.end_ms, next.start_ms
                ),
            ));
        }
        // Replace every stored cut behind the targeted visible part with
        // the new range (stored inside the window); a neighbour the new
        // range touches merges into it, so stored cuts stay sorted and
        // merged when they touch. Stored cuts behind no visible part
        // (wholly outside the window) are kept unchanged.
        let mut start_ms = clamped.start_ms;
        let mut end_ms = clamped.end_ms;
        let mut cuts: Vec<MediaCut> = Vec::new();
        for cut in normalized_cuts(&state.cuts) {
            match clamped_to_window(cut, &map) {
                Some(effective)
                    if effective.start_ms < target.end_ms && target.start_ms < effective.end_ms =>
                {
                    continue;
                }
                Some(effective) if effective.start_ms <= end_ms && start_ms <= effective.end_ms => {
                    start_ms = start_ms.min(effective.start_ms);
                    end_ms = end_ms.max(effective.end_ms);
                }
                _ => cuts.push(cut),
            }
        }
        cuts.push(MediaCut { start_ms, end_ms });
        cuts.sort();
        // Split points inside the changed removed part go with it.
        let splits: Vec<u64> = state
            .splits
            .iter()
            .copied()
            .filter(|split| *split < start_ms || *split >= end_ms)
            .collect();
        let removed_splits = state.splits.len().saturating_sub(splits.len());
        check_kept_parts(C, state.trim, &cuts, file_ms, true)?;
        let mut extra = Vec::new();
        if removed_splits > 0 {
            extra.push(("removed_splits", json!(removed_splits)));
        }
        Ok(MediaProposal {
            trim: state.trim,
            cuts,
            splits,
            extra,
        })
    })
}

pub(super) fn media_clear_cuts(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "media.clear_cuts";
    let file_ms = parse_file_ms(C, p)?;
    run_media_timeline(s, p, C, file_ms, |state| {
        let mut extra = Vec::new();
        if !state.cuts.is_empty() {
            extra.push(("cleared_cuts", json!(state.cuts.len())));
        }
        Ok(MediaProposal {
            trim: state.trim,
            cuts: Vec::new(),
            splits: state.splits.clone(),
            extra,
        })
    })
}

fn validate_trim_value(cmd: &str, trim: Trim) -> Result<Trim> {
    if trim.start_ms > MAX_TRIM_MS {
        return Err(bad(
            cmd,
            format!("`start_ms` must be at most {MAX_TRIM_MS}"),
        ));
    }
    if let Some(end_ms) = trim.end_ms {
        if end_ms > MAX_TRIM_MS {
            return Err(bad(cmd, format!("`end_ms` must be at most {MAX_TRIM_MS}")));
        }
        if end_ms <= trim.start_ms {
            return Err(bad(cmd, "`end_ms` must be after `start_ms`"));
        }
    }
    Ok(trim)
}

pub(super) fn media_set_trim(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "media.set_trim";
    let file_ms = parse_file_ms(C, p)?;
    // Canonical shape: {"trim": {...} | null}. Flat start_ms/end_ms (with
    // a null start_ms resetting) is also accepted.
    let next_trim: Option<Trim> = match obj(C, p)?.get("trim") {
        Some(Json::Null) => None,
        Some(value) => {
            let trim: Trim = serde_json::from_value(value.clone())
                .map_err(|e| bad(C, format!("`trim`: {e}")))?;
            Some(validate_trim_value(C, trim)?)
        }
        None => match obj(C, p)?.get("start_ms") {
            Some(Json::Null) => None,
            Some(_) => {
                let start_ms = parse_file_time(C, p, "start_ms")?;
                let end_ms: Option<u64> = opt(C, p, "end_ms")?;
                if end_ms.is_some_and(|v| v > MAX_TRIM_MS) {
                    return Err(bad(C, format!("`end_ms` must be at most {MAX_TRIM_MS}")));
                }
                Some(validate_trim_value(C, Trim { start_ms, end_ms })?)
            }
            None => {
                return Err(bad(
                    C,
                    "missing `trim` (pass a trim object or null to reset)",
                ));
            }
        },
    };
    if let (Some(trim), Some(file_end)) = (next_trim, file_ms) {
        if trim.start_ms >= file_end {
            return Err(bad(
                C,
                format!(
                    "`start_ms` ({}) is at or past the end of the file ({file_end} ms)",
                    trim.start_ms
                ),
            ));
        }
        if trim.end_ms.is_some_and(|end| end > file_end) {
            return Err(bad(
                C,
                format!("`end_ms` is past the end of the file ({file_end} ms)"),
            ));
        }
    }
    run_media_timeline(s, p, C, file_ms, |state| {
        check_kept_parts(C, next_trim, &state.cuts, file_ms, true)?;
        Ok(MediaProposal {
            trim: next_trim,
            cuts: state.cuts.clone(),
            splits: state.splits.clone(),
            extra: Vec::new(),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::trigger_references_target;
    use coursecraft_course::{Action, CmpOp, Condition, Event, Trigger, Value, ValueSource};

    fn dummy_trigger(when: Event, condition: Option<Condition>) -> Trigger {
        Trigger {
            disabled: false,
            when,
            condition,
            action: Action::PrintSlide,
        }
    }

    #[test]
    fn m55a_m04_trigger_walker_catches_timer_remaining() {
        let on_var = dummy_trigger(
            Event::VariableChanges {
                variable: "Timer.t1.Remaining".to_owned(),
            },
            None,
        );
        assert!(trigger_references_target(&on_var, "t1"));
        assert!(!trigger_references_target(&on_var, "t2"));

        let unrelated_var = dummy_trigger(
            Event::VariableChanges {
                variable: "score".to_owned(),
            },
            None,
        );
        assert!(!trigger_references_target(&unrelated_var, "t1"));

        let cond_lhs = dummy_trigger(
            Event::Submit,
            Some(Condition::Compare {
                variable: "Timer.t1.Remaining".to_owned(),
                op: CmpOp::Eq,
                value: ValueSource::Constant(Value::Number(0.0)),
            }),
        );
        assert!(trigger_references_target(&cond_lhs, "t1"));
        assert!(!trigger_references_target(&cond_lhs, "t2"));

        let cond_rhs = dummy_trigger(
            Event::Submit,
            Some(Condition::Compare {
                variable: "elapsed".to_owned(),
                op: CmpOp::Lt,
                value: ValueSource::Variable {
                    variable: "Timer.t1.Remaining".to_owned(),
                },
            }),
        );
        assert!(trigger_references_target(&cond_rhs, "t1"));
        assert!(!trigger_references_target(&cond_rhs, "t2"));
    }
}
