//! Retiming WebVTT caption cues through a clip's time map.
//!
//! Publishing renders a cut clip into a new file whose time is clip
//! time, and the destructive audio/video editors render edits into a
//! new file the same way. Both point the clip at a caption file whose
//! cues must already be in that new file's time, so the retiming lives
//! here, once, over kept segments: a cue spanning a removed part is
//! shortened by the removed overlap, a cue wholly inside one is left
//! out, and identifiers, cue settings, styles, notes and text stay
//! exactly as they are.

use crate::clip_map::ClipMap;
use crate::media_edit::{EditSegment, EditTimeMap, MediaEdit};

/// One kept piece to retime through: `[src_start_ms, src_end_ms)` in
/// the times the caption file currently uses, starting at
/// `dst_start_ms` in the new times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RetimeSegment {
    src_start_ms: u64,
    src_end_ms: Option<u64>,
    dst_start_ms: u64,
}

fn segments_of_map(map: &ClipMap) -> Vec<RetimeSegment> {
    let mut out = Vec::with_capacity(map.kept_parts().len());
    let mut dst_start_ms = 0u64;
    for part in map.kept_parts() {
        out.push(RetimeSegment {
            src_start_ms: part.start_ms,
            src_end_ms: part.end_ms,
            dst_start_ms,
        });
        match part.len_ms() {
            Some(len) => dst_start_ms = dst_start_ms.saturating_add(len),
            None => break,
        }
    }
    out
}

fn segments_of_edits(map: &EditTimeMap) -> Vec<RetimeSegment> {
    map.segments()
        .iter()
        .map(|seg: &EditSegment| RetimeSegment {
            src_start_ms: seg.src_start_ms,
            src_end_ms: seg.src_end_ms,
            dst_start_ms: seg.dst_start_ms,
        })
        .collect()
}

/// The new-time interval of `[start_ms, end_ms)`: the kept segments
/// joined, shortened over removed parts, or `None` when nothing of the
/// span survives.
fn convert_span(segments: &[RetimeSegment], start_ms: u64, end_ms: u64) -> Option<(u64, u64)> {
    if end_ms <= start_ms {
        return None;
    }
    let mut first: Option<u64> = None;
    let mut last: Option<u64> = None;
    for seg in segments {
        let seg_start = start_ms.max(seg.src_start_ms);
        let seg_end = seg.src_end_ms.map_or(end_ms, |end| end_ms.min(end));
        if seg_start >= seg_end {
            continue;
        }
        let clip_start = seg
            .dst_start_ms
            .saturating_add(seg_start.saturating_sub(seg.src_start_ms));
        let clip_end = seg
            .dst_start_ms
            .saturating_add(seg_end.saturating_sub(seg.src_start_ms));
        if first.is_none() {
            first = Some(clip_start);
        }
        last = Some(clip_end);
    }
    match (first, last) {
        (Some(start), Some(end)) if start < end => Some((start, end)),
        _ => None,
    }
}

/// One WebVTT timestamp (`mm:ss.mmm` or `hh:mm:ss.mmm`) in milliseconds.
fn parse_vtt_timestamp(raw: &str) -> Option<u64> {
    let (clock, millis) = raw.split_once('.')?;
    if millis.len() != 3 || !millis.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let millis: u64 = millis.parse().ok()?;
    let fields: Vec<&str> = clock.split(':').collect();
    let (hours, minutes, seconds): (&str, &str, &str) = match fields.as_slice() {
        [minutes, seconds] => ("0", minutes, seconds),
        [hours, minutes, seconds] => (hours, minutes, seconds),
        _ => return None,
    };
    let num = |f: &str| -> Option<u64> {
        (!f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()))
            .then(|| f.parse().ok())
            .flatten()
    };
    let minutes = num(minutes)?;
    let seconds = num(seconds)?;
    if minutes > 59 || seconds > 59 {
        return None;
    }
    num(hours)?
        .checked_mul(3_600_000)?
        .checked_add(minutes.checked_mul(60_000)?)?
        .checked_add(seconds.checked_mul(1_000)?)?
        .checked_add(millis)
}

/// A WebVTT timestamp for `ms`, in the same width as the timestamp it
/// replaces: `hh:mm:ss.mmm` when the original named hours or `ms` is at
/// least one hour (`3_600_000` ms), otherwise `mm:ss.mmm`.
fn format_vtt_timestamp(ms: u64, with_hours: bool) -> String {
    if with_hours || ms >= 3_600_000 {
        format!(
            "{:02}:{:02}:{:02}.{:03}",
            ms / 3_600_000,
            ms / 60_000 % 60,
            ms / 1_000 % 60,
            ms % 1_000
        )
    } else {
        format!(
            "{:02}:{:02}.{:03}",
            ms / 60_000,
            ms / 1_000 % 60,
            ms % 1_000
        )
    }
}

/// Whether a WebVTT timestamp token named an hours field.
fn timestamp_has_hours(raw: &str) -> bool {
    raw.split('.')
        .next()
        .is_some_and(|clock| clock.matches(':').count() >= 2)
}

/// What retiming does to one caption block.
enum CaptionBlock {
    /// The block with its timing line rewritten.
    Kept(Vec<String>),
    /// A readable cue whose span leaves nothing: left out.
    Dropped,
    /// No readable timing (a note, a style, a malformed cue): unchanged.
    Unchanged,
}

/// Rewrite one caption block: only the two timestamps on its timing
/// line change, so everything else on the line stays verbatim.
fn convert_caption_block(lines: &[&str], segments: &[RetimeSegment]) -> CaptionBlock {
    // Notes, styles and regions are not cues, even when their text holds
    // an arrow: they stay exactly as they are.
    if let Some(first) = lines.first().map(|l| l.trim_start())
        && (first == "NOTE"
            || first.starts_with("NOTE ")
            || first.starts_with("NOTE\t")
            || first == "STYLE"
            || first == "REGION")
    {
        return CaptionBlock::Unchanged;
    }
    let Some(timing_at) = lines.iter().position(|line| line.contains("-->")) else {
        return CaptionBlock::Unchanged;
    };
    let Some(line) = lines.get(timing_at).copied() else {
        return CaptionBlock::Unchanged;
    };
    let Some(arrow) = line.find("-->") else {
        return CaptionBlock::Unchanged;
    };
    let (before, after) = line.split_at(arrow);
    let start_end = before.trim_end().len();
    let start_begin = before[..start_end]
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(i, c)| i + c.len_utf8());
    let after_arrow = after.get(3..).unwrap_or_default();
    let end_begin = arrow + 3 + (after_arrow.len() - after_arrow.trim_start().len());
    let end_rest = line.get(end_begin..).unwrap_or_default();
    let end_len = end_rest.find(char::is_whitespace).unwrap_or(end_rest.len());
    let end_end = end_begin + end_len;
    let (Some(start_raw), Some(end_raw)) = (
        line.get(start_begin..start_end),
        line.get(end_begin..end_end),
    ) else {
        return CaptionBlock::Unchanged;
    };
    let (Some(start_ms), Some(end_ms)) =
        (parse_vtt_timestamp(start_raw), parse_vtt_timestamp(end_raw))
    else {
        return CaptionBlock::Unchanged;
    };
    let Some((clip_start, clip_end)) = convert_span(segments, start_ms, end_ms) else {
        return CaptionBlock::Dropped;
    };
    let mut out: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
    let new_line = format!(
        "{}{}{}{}{}",
        line.get(..start_begin).unwrap_or_default(),
        format_vtt_timestamp(clip_start, timestamp_has_hours(start_raw)),
        // Everything between the timestamps (the arrow and its spacing)
        // stays as it was.
        line.get(start_end..end_begin).unwrap_or(" --> "),
        format_vtt_timestamp(clip_end, timestamp_has_hours(end_raw)),
        line.get(end_end..).unwrap_or_default()
    );
    if let Some(slot) = out.get_mut(timing_at) {
        *slot = new_line;
    }
    CaptionBlock::Kept(out)
}

/// Split normalized WebVTT text into blocks separated by blank lines
/// (lines that are empty or contain only whitespace).
fn split_vtt_blocks(text: &str) -> Vec<Vec<&str>> {
    let mut blocks = Vec::new();
    let mut current = Vec::new();
    for line in text.split('\n') {
        if line.trim().is_empty() {
            if !current.is_empty() {
                blocks.push(std::mem::take(&mut current));
            }
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        blocks.push(current);
    }
    blocks
}

fn retime_with_segments(bytes: &[u8], segments: &[RetimeSegment]) -> Vec<u8> {
    let decoded = String::from_utf8_lossy(bytes).into_owned();
    let (bom, text) = match decoded.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest),
        None => ("", decoded.as_str()),
    };
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::from(bom);
    let mut first_block = true;
    for lines in split_vtt_blocks(&normalized) {
        if first_block {
            // The WEBVTT header block (with any metadata lines) is kept
            // verbatim; it carries no cue timing of its own.
            first_block = false;
            out.push_str(&lines.join("\n"));
            out.push_str("\n\n");
            continue;
        }
        match convert_caption_block(&lines, segments) {
            CaptionBlock::Kept(kept) => {
                out.push_str(&kept.join("\n"));
                out.push_str("\n\n");
            }
            CaptionBlock::Dropped => {}
            CaptionBlock::Unchanged => {
                out.push_str(&lines.join("\n"));
                out.push_str("\n\n");
            }
        }
    }
    out.into_bytes()
}

/// Retime a caption file from file time to clip time through a clip's
/// `ClipMap`: publishing uses this for the rendered file it ships, so
/// the published captions match the published media.
#[must_use]
pub fn retime_webvtt(bytes: &[u8], map: &ClipMap) -> Vec<u8> {
    retime_with_segments(bytes, &segments_of_map(map))
}

/// Retime a caption file from the original file's time into the time
/// of a file rendered from `edits` (see [`EditTimeMap`]): the
/// destructive editors use this for the new caption asset they attach
/// in the same undo step as the rendered media.
#[must_use]
pub fn retime_webvtt_through_edits(
    bytes: &[u8],
    edits: &[MediaEdit],
    duration_ms: Option<u64>,
) -> Vec<u8> {
    let map = EditTimeMap::new(edits, duration_ms);
    retime_with_segments(bytes, &segments_of_edits(&map))
}
