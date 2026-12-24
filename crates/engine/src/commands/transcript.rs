//! Transcript sync and caption commands.

use coursecraft_course::{
    AnimEffect, Animation, ClipMap, MAX_PARAGRAPH_STARTS, MediaCut, ObjectKind, Sequence,
    Transcript, Trim, bullet_paragraph_texts, clip_transcript_segments, plan_sync,
    plan_sync_segmented,
};
use serde::Deserialize;
use serde_json::{Value as Json, json};

use super::{MAX_DURATION_MS, bad, find_object_mut, keep_valid, opt, req, slide_mut};
use crate::{EngineError, Result, Session};

fn object_targets(
    slide: &coursecraft_course::Slide,
    layer: Option<&str>,
    selected: Option<&[String]>,
) -> Vec<coursecraft_course::SyncTarget> {
    let objects: &[coursecraft_course::Object] = match layer {
        Some(lid) => match slide.layer(lid) {
            Some(l) => &l.objects,
            None => &[],
        },
        None => &slide.objects,
    };
    let mut out = Vec::new();
    for obj in objects {
        if selected.is_some_and(|sel| !sel.iter().any(|id| id == &obj.id)) {
            continue;
        }
        let Some(text) = obj.kind.paragraph_animation_text() else {
            continue;
        };
        if text.trim().is_empty() {
            continue;
        }
        let by_paragraph = obj
            .entrance
            .as_ref()
            .is_some_and(|a| a.sequence == Sequence::ByParagraph);
        let paras = bullet_paragraph_texts(&text);
        let bulleted = paras.iter().filter(|p| !p.trim().is_empty()).count() > 1;
        if by_paragraph || bulleted {
            for (idx, para) in paras.iter().enumerate() {
                if para.trim().is_empty() {
                    continue;
                }
                out.push(coursecraft_course::SyncTarget {
                    object_id: obj.id.clone(),
                    part: Some(idx),
                    text: para.clone(),
                });
            }
        } else {
            out.push(coursecraft_course::SyncTarget {
                object_id: obj.id.clone(),
                part: None,
                text: text.into_owned(),
            });
        }
    }
    out
}

pub(super) fn slide_plan_transcript_sync(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.plan_transcript_sync";
    let sid: String = req(C, p, "slide")?;
    let lid: Option<String> = opt(C, p, "layer")?;
    let transcript: Transcript = req(C, p, "transcript")?;
    let selected: Option<Vec<String>> = opt(C, p, "objects")?;
    let clip_start_given: Option<u32> = opt(C, p, "clip_start_ms")?;
    // Optional clip whose kept parts (trim and removed parts, in file
    // time) the transcript words are mapped through. Without one (and
    // without explicit `trim`/`cuts`), the transcript is used as given.
    let clip_id: Option<String> = opt(C, p, "clip")?;
    let explicit_cuts: Option<Vec<MediaCut>> = opt(C, p, "cuts")?;
    let params_obj = super::obj(C, p)?;
    let explicit_trim: Option<Option<Trim>> = match params_obj.get("trim") {
        None => None,
        Some(Json::Null) => Some(None),
        Some(value) => Some(Some(
            serde_json::from_value(value.clone()).map_err(|e| bad(C, format!("`trim`: {e}")))?,
        )),
    };
    let slide = s
        .course
        .slide(&sid)
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
    if let Some(lid) = &lid {
        slide
            .layer(lid)
            .ok_or_else(|| EngineError::NotFound(format!("layer {lid:?} is not on this slide")))?;
    }
    // Re-run parse sanitisation so a raw command payload cannot smuggle oversized lists.
    let bytes = coursecraft_course::to_transcript_json(&transcript)
        .map_err(|e| bad(C, format!("`transcript`: {e}")))?;
    let transcript = coursecraft_course::parse_transcript(&bytes)
        .map_err(|e| bad(C, format!("`transcript`: {e}")))?;
    let targets = object_targets(slide, lid.as_deref(), selected.as_deref());
    // Resolve the clip map, if the caller named a clip or gave explicit
    // trim/cuts. Words in removed parts are then not used, planned
    // times are clip times, and no phrase matches across a join.
    let (clip_map, clip_start_ms): (Option<ClipMap>, u32) = if let Some(clip_id) = &clip_id {
        let (clip, owner) = slide.object(clip_id).ok_or_else(|| {
            EngineError::NotFound(format!("clip {clip_id:?} is not on slide {sid:?}"))
        })?;
        if owner != lid.as_deref() {
            return Err(bad(
                C,
                format!("clip {clip_id:?} is not on the named slide or layer"),
            ));
        }
        let (trim, cuts) = match &clip.kind {
            ObjectKind::Audio { trim, cuts, .. } | ObjectKind::Video { trim, cuts, .. } => {
                (*trim, cuts.clone())
            }
            _ => {
                return Err(bad(C, format!("clip {clip_id:?} is not audio or video")));
            }
        };
        let start = clip_start_given.unwrap_or(clip.timing.start_ms);
        (Some(ClipMap::new(trim, &cuts, None)), start)
    } else if explicit_cuts.is_some() || explicit_trim.is_some() {
        let trim = explicit_trim.unwrap_or(None);
        let cuts = explicit_cuts.unwrap_or_default();
        (
            Some(ClipMap::new(trim, &cuts, None)),
            clip_start_given.unwrap_or(0),
        )
    } else {
        (None, clip_start_given.unwrap_or(0))
    };
    let proposals = match &clip_map {
        Some(map) => {
            let segments = clip_transcript_segments(&transcript, map);
            plan_sync_segmented(&targets, &segments, clip_start_ms)
        }
        None => plan_sync(&targets, &transcript, clip_start_ms),
    };
    let flagged_count = proposals.iter().filter(|pr| pr.flagged).count();
    let proposals_json: Vec<Json> = proposals
        .iter()
        .map(|pr| {
            json!({
                "object": pr.object_id,
                "part": pr.part,
                "text": pr.text,
                "matched_phrase": pr.matched_phrase,
                "start_ms": pr.start_ms,
                "score": pr.score,
                "flagged": pr.flagged,
            })
        })
        .collect();
    Ok(json!({ "proposals": proposals_json, "flagged_count": flagged_count }))
}

#[derive(Debug, Deserialize)]
struct SyncEntry {
    object: String,
    #[serde(default)]
    start_ms: Option<u32>,
    #[serde(default)]
    end_ms: Option<u32>,
    #[serde(default)]
    paragraph_starts_ms: Option<Vec<u32>>,
    #[serde(default)]
    enable_by_paragraph: Option<bool>,
}

pub(super) fn slide_sync_to_transcript(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "slide.sync_to_transcript";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let lid: Option<String> = opt(C, p, "layer")?;
    let entries: Vec<SyncEntry> = req(C, p, "entries")?;
    let extend_owner: bool = opt(C, p, "extend_owner")?.unwrap_or(true);
    if entries.is_empty() {
        return Err(bad(C, "`entries` cannot be empty"));
    }
    if entries.len() > 10_000 {
        return Err(bad(C, "`entries` is too large"));
    }
    // Validate everything before mutating.
    {
        let slide = s
            .course
            .slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        if let Some(l) = &lid {
            slide.layer(l).ok_or_else(|| {
                EngineError::NotFound(format!("layer {l:?} is not on this slide"))
            })?;
        }
        let mut seen = std::collections::HashSet::new();
        for entry in &entries {
            if !seen.insert(&entry.object) {
                return Err(bad(C, "each object may occur only once in the entries"));
            }
            let (obj, owner) = slide.object(&entry.object).ok_or_else(|| {
                EngineError::NotFound(format!("object {:?} is not on slide {sid:?}", entry.object))
            })?;
            if owner != lid.as_deref() {
                return Err(match &lid {
                    Some(l) => bad(
                        C,
                        format!("object {:?} is not on layer {l:?}", entry.object),
                    ),
                    None => bad(
                        C,
                        format!("object {:?} is not on the base slide", entry.object),
                    ),
                });
            }
            if entry.start_ms.is_some_and(|v| v > MAX_DURATION_MS)
                || entry.end_ms.is_some_and(|v| v > MAX_DURATION_MS)
            {
                return Err(bad(C, "entry times exceed the maximum timeline duration"));
            }
            if let Some(end) = entry.end_ms {
                let effective_start = entry.start_ms.unwrap_or(obj.timing.start_ms);
                if end <= effective_start {
                    return Err(bad(C, "`end_ms` must be after `start_ms`"));
                }
            }
            let enable = entry.enable_by_paragraph.unwrap_or(false);
            if let Some(starts) = &entry.paragraph_starts_ms {
                if starts.len() > MAX_PARAGRAPH_STARTS {
                    return Err(bad(C, "too many paragraph starts"));
                }
                if !starts.is_sorted() {
                    return Err(bad(C, "paragraph starts must be in order"));
                }
                if starts.iter().any(|v| *v > MAX_DURATION_MS) {
                    return Err(bad(C, "paragraph starts exceed the maximum duration"));
                }
                if !starts.is_empty()
                    && (!obj.kind.allows_paragraph_starts()
                        || (!enable
                            && !obj
                                .entrance
                                .as_ref()
                                .is_some_and(|a| a.sequence == Sequence::ByParagraph)))
                {
                    return Err(bad(
                        C,
                        "paragraph starts require a by-paragraph object entrance",
                    ));
                }
            }
        }
    }
    // Locked objects never move: their entries are skipped (the rest still
    // apply), so neither the editor nor CLI/MCP callers can time a lock.
    let (applied_ids, skipped): (Vec<String>, usize) = {
        let slide = s
            .course
            .slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        let mut applied_ids = Vec::new();
        let mut skipped = 0usize;
        for entry in &entries {
            let locked = slide
                .object(&entry.object)
                .is_some_and(|(obj, _)| obj.locked);
            if locked {
                skipped += 1;
            } else {
                applied_ids.push(entry.object.clone());
            }
        }
        (applied_ids, skipped)
    };
    let group_anchors = {
        let slide = s
            .course
            .slide(&sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        let moving: Vec<String> = entries
            .iter()
            .filter(|entry| entry.start_ms.is_some() && applied_ids.contains(&entry.object))
            .map(|entry| entry.object.clone())
            .collect();
        super::object::group_emphasis_anchors(slide, &moving)
    };
    let applied_set: std::collections::HashSet<&str> =
        applied_ids.iter().map(String::as_str).collect();
    let mut needed: u32 = 0;
    let slide = slide_mut(s, &sid)?;
    let owner_duration = lid
        .as_deref()
        .and_then(|id| slide.layer(id))
        .map_or(slide.duration_ms, |layer| layer.duration_ms);
    for entry in entries
        .iter()
        .filter(|entry| applied_set.contains(entry.object.as_str()))
    {
        let obj = find_object_mut(slide, &entry.object)?;
        if let Some(new_start) = entry.start_ms {
            let old_start = obj.timing.start_ms;
            obj.timing.start_ms = new_start;
            super::object::shift_emphasis_slice(&mut obj.emphasis, old_start, new_start);
            if entry.end_ms.is_none()
                && let Some(old_end) = obj.timing.end_ms
                && old_end <= new_start
            {
                let dur = old_end.saturating_sub(old_start);
                obj.timing.end_ms = Some(
                    new_start
                        .checked_add(dur)
                        .filter(|&e| e <= MAX_DURATION_MS && e > new_start)
                        .ok_or_else(|| {
                            bad(C, "the moved object would exceed the timeline limit")
                        })?,
                );
            }
        }
        if let Some(end) = entry.end_ms {
            obj.timing.end_ms = Some(end);
        }
        let enable = entry.enable_by_paragraph.unwrap_or(false);
        if enable && obj.kind.allows_paragraph_starts() {
            match &mut obj.entrance {
                None => {
                    obj.entrance = Some(Animation {
                        effect: AnimEffect {
                            id: "fade".to_owned(),
                            ..AnimEffect::default()
                        },
                        duration_ms: 500,
                        easing: Default::default(),
                        sequence: Sequence::ByParagraph,
                        paragraph_starts_ms: entry
                            .paragraph_starts_ms
                            .clone()
                            .filter(|v| !v.is_empty()),
                    });
                }
                Some(anim) => {
                    anim.sequence = Sequence::ByParagraph;
                    if let Some(starts) = &entry.paragraph_starts_ms {
                        anim.paragraph_starts_ms = if starts.is_empty() {
                            None
                        } else {
                            Some(starts.clone())
                        };
                    }
                }
            }
        } else if let Some(starts) = &entry.paragraph_starts_ms
            && let Some(anim) = &mut obj.entrance
        {
            anim.paragraph_starts_ms = if starts.is_empty() {
                None
            } else {
                Some(starts.clone())
            };
        }
        let start = obj.timing.start_ms;
        let entrance_time = obj.entrance.as_ref().map_or(1, |anim| {
            let offset = anim.custom_paragraph_starts().map_or(0, |starts| {
                let count = obj
                    .kind
                    .paragraph_animation_text()
                    .map_or(1, |text| coursecraft_course::bullet_paragraph_count(&text));
                coursecraft_course::resolve_paragraph_start_ms(
                    starts,
                    count.saturating_sub(1),
                    anim.duration_ms,
                )
                .max(starts.iter().copied().max().unwrap_or(0))
            });
            offset.saturating_add(anim.duration_ms.max(1))
        });
        let finish = start
            .checked_add(entrance_time)
            .filter(|ms| *ms <= MAX_DURATION_MS)
            .ok_or_else(|| bad(C, "the synced entrance would exceed the timeline limit"))?;
        if obj.timing.end_ms.is_some_and(|end| end < finish) {
            return Err(bad(
                C,
                format!(
                    "the entrance of object {:?} would finish after its end time; extend its timing or choose earlier starts",
                    entry.object
                ),
            ));
        }
        let obj_needed = obj.timing.end_ms.unwrap_or(finish).max(finish);
        if !extend_owner && obj_needed > owner_duration {
            return Err(bad(
                C,
                "the synced timing exceeds the owner duration; extend the timeline or choose earlier starts",
            ));
        }
        needed = needed.max(obj_needed);
    }
    super::object::shift_group_emphasis(slide, &group_anchors)?;
    if extend_owner && needed > 0 {
        let needed = needed.min(MAX_DURATION_MS);
        match &lid {
            Some(l) => {
                if let Some(layer) = slide.layers.iter_mut().find(|layer| &layer.id == l)
                    && needed > layer.duration_ms
                {
                    layer.duration_ms = needed;
                }
            }
            None => {
                if needed > slide.duration_ms {
                    slide.duration_ms = needed;
                }
            }
        }
    }
    let count = applied_ids.len();
    keep_valid(s, was_valid)?;
    Ok(json!({ "updated": count, "skipped_locked": skipped }))
}

pub(super) fn transcript_to_webvtt(s: &mut Session, p: &Json) -> Result<Json> {
    let _ = s;
    const C: &str = "transcript.to_webvtt";
    let transcript: Transcript = req(C, p, "transcript")?;
    let max_chars: usize = opt(C, p, "max_chars")?.unwrap_or(84);
    let max_duration_ms: u64 = opt(C, p, "max_duration_ms")?.unwrap_or(6000);
    let bytes = coursecraft_course::to_transcript_json(&transcript)
        .map_err(|e| bad(C, format!("`transcript`: {e}")))?;
    let transcript = coursecraft_course::parse_transcript(&bytes)
        .map_err(|e| bad(C, format!("`transcript`: {e}")))?;
    let raw =
        coursecraft_course::words_to_webvtt_cues(&transcript.words, max_chars, max_duration_ms);
    let cues = coursecraft_media::transcript_cues(raw, max_chars, max_duration_ms)
        .map_err(|e| bad(C, e))?;
    let vtt = coursecraft_media::to_webvtt(&cues);
    let cues_json: Vec<Json> = cues
        .iter()
        .map(|cue| json!({ "start_ms": cue.start_ms, "end_ms": cue.end_ms, "text": cue.text }))
        .collect();
    Ok(json!({ "vtt": vtt, "cues": cues_json }))
}
