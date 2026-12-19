//! Transcript sync and caption commands.

use coursecraft_course::{
    AnimEffect, Animation, MAX_PARAGRAPH_STARTS, Sequence, Transcript, bullet_paragraph_texts,
    plan_sync,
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
    let mut objects: Vec<&coursecraft_course::Object> = Vec::new();
    match layer {
        Some(lid) => {
            if let Some(l) = slide.layer(lid) {
                objects.extend(l.objects.iter());
            }
        }
        None => {
            objects.extend(slide.objects.iter());
            for l in &slide.layers {
                objects.extend(l.objects.iter());
            }
        }
    }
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
    let clip_start_ms: u32 = opt(C, p, "clip_start_ms")?.unwrap_or(0);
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
    let proposals = plan_sync(&targets, &transcript, clip_start_ms);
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
        for entry in &entries {
            let (obj, owner) = slide.object(&entry.object).ok_or_else(|| {
                EngineError::NotFound(format!("object {:?} is not on slide {sid:?}", entry.object))
            })?;
            if let Some(l) = &lid
                && owner != Some(l.as_str())
            {
                return Err(bad(
                    C,
                    format!("object {:?} is not on layer {l:?}", entry.object),
                ));
            }
            if entry.start_ms.is_some_and(|v| v > MAX_DURATION_MS)
                || entry.end_ms.is_some_and(|v| v > MAX_DURATION_MS)
            {
                return Err(bad(C, "entry times exceed the maximum timeline duration"));
            }
            if let (Some(start), Some(end)) = (entry.start_ms, entry.end_ms)
                && end < start
            {
                return Err(bad(C, "`end_ms` cannot be before `start_ms`"));
            }
            if let Some(starts) = &entry.paragraph_starts_ms {
                if starts.len() > MAX_PARAGRAPH_STARTS {
                    return Err(bad(C, "too many paragraph starts"));
                }
                if starts.iter().any(|v| *v > MAX_DURATION_MS) {
                    return Err(bad(C, "paragraph starts exceed the maximum duration"));
                }
            }
            let _ = obj;
        }
    }
    let mut needed: u32 = 0;
    let slide = slide_mut(s, &sid)?;
    for entry in &entries {
        let obj = find_object_mut(slide, &entry.object)?;
        if let Some(start) = entry.start_ms {
            obj.timing.start_ms = start;
        }
        if let Some(end) = entry.end_ms {
            obj.timing.end_ms = Some(end);
        }
        let enable = entry.enable_by_paragraph.unwrap_or(false);
        if enable && obj.entrance.is_none() && obj.kind.allows_paragraph_starts() {
            obj.entrance = Some(Animation {
                effect: AnimEffect {
                    id: "fade".to_owned(),
                    ..AnimEffect::default()
                },
                duration_ms: 500,
                easing: Default::default(),
                sequence: Sequence::ByParagraph,
                paragraph_starts_ms: entry.paragraph_starts_ms.clone().filter(|v| !v.is_empty()),
            });
        } else if let Some(starts) = &entry.paragraph_starts_ms
            && let Some(anim) = &mut obj.entrance
        {
            anim.paragraph_starts_ms = if starts.is_empty() {
                None
            } else {
                Some(starts.clone())
            };
        }
        let obj_needed = obj
            .timing
            .end_ms
            .unwrap_or(obj.timing.start_ms)
            .max(obj.timing.start_ms);
        let para_needed = obj
            .entrance
            .as_ref()
            .and_then(|a| a.paragraph_starts_ms.as_ref())
            .and_then(|starts| starts.last().copied())
            .map_or(0, |last| obj.timing.start_ms.saturating_add(last));
        needed = needed.max(obj_needed).max(para_needed);
    }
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
    let count = entries.len();
    keep_valid(s, was_valid)?;
    Ok(json!({ "updated": count }))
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
    let cues: Vec<coursecraft_media::Cue> = raw
        .iter()
        .map(|(start_ms, end_ms, text)| coursecraft_media::Cue {
            start_ms: *start_ms,
            end_ms: *end_ms,
            text: text.clone(),
        })
        .collect();
    let vtt = coursecraft_media::to_webvtt(&cues);
    let cues_json: Vec<Json> = raw
        .iter()
        .map(|(start_ms, end_ms, text)| {
            json!({ "start_ms": start_ms, "end_ms": end_ms, "text": text })
        })
        .collect();
    Ok(json!({ "vtt": vtt, "cues": cues_json }))
}
