//! Destructive audio and video edit operations and their validation rules.

use serde::{Deserialize, Serialize};

use crate::model::CropRect;

/// Maximum number of edit operations in one destructive edit request.
pub const MAX_MEDIA_EDITS: usize = 64;
/// Maximum duration of one inserted silence span in milliseconds (5 minutes).
pub const MAX_SILENCE_MS: u64 = 5 * 60 * 1000;
/// Maximum duration handled by media editing in milliseconds (60 minutes).
pub const MAX_MEDIA_EDIT_DURATION_MS: u64 = 60 * 60 * 1000;
/// Maximum linear volume gain multiplier.
pub const MAX_GAIN: f32 = 4.0;

/// One destructive edit operation applied to an audio or video asset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum MediaEdit {
    /// Keep only `[start_ms, end_ms)` and drop everything outside.
    KeepRange { start_ms: u64, end_ms: u64 },
    /// Delete `[start_ms, end_ms)` and splice the remainder together.
    CutRange { start_ms: u64, end_ms: u64 },
    /// Insert `duration_ms` of silence at `at_ms` (audio only).
    InsertSilence { at_ms: u64, duration_ms: u64 },
    /// Linearly ramp gain from `0.0` to `1.0` over `[start_ms, end_ms)`.
    FadeIn { start_ms: u64, end_ms: u64 },
    /// Linearly ramp gain from `1.0` to `0.0` over `[start_ms, end_ms)`.
    FadeOut { start_ms: u64, end_ms: u64 },
    /// Multiply amplitude by linear `gain` (`0.0..=4.0`), either across the
    /// whole clip (`start_ms` and `end_ms` both `None`) or over `[start_ms, end_ms)`.
    Volume {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start_ms: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end_ms: Option<u64>,
        gain: f32,
    },
    /// Crop video frames to normalised `0.0..=1.0` rectangle (video only).
    Crop { rect: CropRect },
}

/// Validate a sequence of [`MediaEdit`] operations before running them.
///
/// When `duration_ms` is `Some(d)`, tracks the running clip duration across
/// sequential `KeepRange`, `CutRange`, and `InsertSilence` operations and
/// verifies every range fits within the clip at that point.
///
/// # Errors
/// Returns a human-readable reason if the list is empty, exceeds caps, uses an
/// operation incompatible with `is_video`, or contains invalid ranges, gains, or
/// crop coordinates.
pub fn validate_media_edits(
    edits: &[MediaEdit],
    duration_ms: Option<u64>,
    is_video: bool,
) -> Result<(), String> {
    if edits.is_empty() {
        return Err("at least one media edit operation is required".to_owned());
    }
    if edits.len() > MAX_MEDIA_EDITS {
        return Err(format!(
            "too many media edit operations ({}, maximum {MAX_MEDIA_EDITS})",
            edits.len()
        ));
    }

    let mut running_duration = match duration_ms {
        Some(d) => {
            if d == 0 {
                return Err("media duration must be greater than 0 ms".to_owned());
            }
            if d > MAX_MEDIA_EDIT_DURATION_MS {
                return Err(format!(
                    "media duration {d} ms exceeds maximum {MAX_MEDIA_EDIT_DURATION_MS} ms"
                ));
            }
            Some(d)
        }
        None => None,
    };

    for (index, edit) in edits.iter().enumerate() {
        validate_one_edit(edit, index, &mut running_duration, is_video)?;
    }

    Ok(())
}

fn validate_one_edit(
    edit: &MediaEdit,
    index: usize,
    running_duration: &mut Option<u64>,
    is_video: bool,
) -> Result<(), String> {
    match edit {
        MediaEdit::KeepRange { start_ms, end_ms } => {
            check_range(*start_ms, *end_ms, *running_duration, index, "keep_range")?;
            if let Some(cur) = running_duration {
                *cur = end_ms - start_ms;
            }
        }
        MediaEdit::CutRange { start_ms, end_ms } => {
            check_range(*start_ms, *end_ms, *running_duration, index, "cut_range")?;
            if let Some(cur) = running_duration {
                let removed = end_ms - start_ms;
                if removed >= *cur {
                    return Err(format!(
                        "edit #{index} (cut_range) cannot delete the entire clip"
                    ));
                }
                *cur -= removed;
            }
        }
        MediaEdit::InsertSilence { at_ms, duration_ms } => {
            if is_video {
                return Err(format!(
                    "edit #{index} (insert_silence) is only valid for audio"
                ));
            }
            if *duration_ms == 0 || *duration_ms > MAX_SILENCE_MS {
                return Err(format!(
                    "edit #{index} (insert_silence) duration {duration_ms} ms must be in 1..={MAX_SILENCE_MS}"
                ));
            }
            match running_duration {
                Some(cur) => {
                    if *at_ms > *cur {
                        return Err(format!(
                            "edit #{index} (insert_silence) at_ms {at_ms} exceeds duration {cur}"
                        ));
                    }
                    let next = cur.checked_add(*duration_ms).ok_or_else(|| {
                        format!("edit #{index} (insert_silence) overflows duration")
                    })?;
                    if next > MAX_MEDIA_EDIT_DURATION_MS {
                        return Err(format!(
                            "edit #{index} (insert_silence) exceeds maximum duration {MAX_MEDIA_EDIT_DURATION_MS} ms"
                        ));
                    }
                    *cur = next;
                }
                None => {
                    if *at_ms > MAX_MEDIA_EDIT_DURATION_MS
                        || at_ms.saturating_add(*duration_ms) > MAX_MEDIA_EDIT_DURATION_MS
                    {
                        return Err(format!(
                            "edit #{index} (insert_silence) exceeds maximum duration {MAX_MEDIA_EDIT_DURATION_MS} ms"
                        ));
                    }
                }
            }
        }
        MediaEdit::FadeIn { start_ms, end_ms } => {
            check_range(*start_ms, *end_ms, *running_duration, index, "fade_in")?;
        }
        MediaEdit::FadeOut { start_ms, end_ms } => {
            check_range(*start_ms, *end_ms, *running_duration, index, "fade_out")?;
        }
        MediaEdit::Volume {
            start_ms,
            end_ms,
            gain,
        } => {
            if !gain.is_finite() || !(0.0..=MAX_GAIN).contains(gain) {
                return Err(format!(
                    "edit #{index} (volume) gain {gain} must be finite and in 0.0..={MAX_GAIN}"
                ));
            }
            match (start_ms, end_ms) {
                (None, None) => {}
                (Some(start), Some(end)) => {
                    check_range(*start, *end, *running_duration, index, "volume")?;
                }
                _ => {
                    return Err(format!(
                        "edit #{index} (volume) must specify both start_ms and end_ms, or neither"
                    ));
                }
            }
        }
        MediaEdit::Crop { rect } => {
            if !is_video {
                return Err(format!("edit #{index} (crop) is only valid for video"));
            }
            check_crop(*rect, index)?;
        }
    }
    Ok(())
}

fn check_range(
    start_ms: u64,
    end_ms: u64,
    running_duration: Option<u64>,
    index: usize,
    op: &str,
) -> Result<(), String> {
    if start_ms >= end_ms {
        return Err(format!(
            "edit #{index} ({op}) start_ms ({start_ms}) must be less than end_ms ({end_ms})"
        ));
    }
    let limit = running_duration.unwrap_or(MAX_MEDIA_EDIT_DURATION_MS);
    if end_ms > limit {
        return Err(format!(
            "edit #{index} ({op}) end_ms ({end_ms}) exceeds limit ({limit})"
        ));
    }
    Ok(())
}

/// One kept piece of a [`MediaEdit`] list, in the two clocks of a
/// destructive edit: `[src_start_ms, src_end_ms)` is a position range in
/// the original file (file time), and `dst_start_ms` is where that piece
/// starts in the rendered file. Pieces are in file order and never
/// overlap; inserted silence appears as a gap between one piece's end in
/// the rendered file and the next piece's start there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditSegment {
    pub src_start_ms: u64,
    pub src_end_ms: Option<u64>,
    pub dst_start_ms: u64,
}

impl EditSegment {
    /// Length of this piece, or `None` when it runs to the end of a file
    /// of unknown length.
    #[must_use]
    pub fn len_ms(self) -> Option<u64> {
        self.src_end_ms
            .map(|end| end.saturating_sub(self.src_start_ms))
    }

    /// Rendered-file end of this piece, or `None` when open-ended.
    #[must_use]
    pub fn dst_end_ms(self) -> Option<u64> {
        self.len_ms()
            .map(|len| self.dst_start_ms.saturating_add(len))
    }
}

/// The time map of a whole [`MediaEdit`] list: every `KeepRange`,
/// `CutRange` and `InsertSilence` applied in order, each edit's times in
/// the running clip exactly as [`validate_media_edits`] defines them.
/// This is the one place that arithmetic lives, so cue points, captions
/// and transcripts rendered into a new file all move by the same map the
/// renderer used. Construction tolerates hostile input: ranges are
/// clamped to the pieces that exist, reversed ranges remove nothing,
/// and an edit list that removes everything maps nothing.
///
/// The map's input clock is the original file's time. Its output clock
/// is the rendered file's time (the new file starts at 0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditTimeMap {
    segments: Vec<EditSegment>,
    output_len: Option<u64>,
}

impl EditTimeMap {
    /// Build the map for `edits` over a file of `duration_ms`
    /// milliseconds (`None` keeps the tail open-ended).
    #[must_use]
    pub fn new(edits: &[MediaEdit], duration_ms: Option<u64>) -> Self {
        let clamped_dur = duration_ms.map(|d| d.min(MAX_MEDIA_EDIT_DURATION_MS));
        let mut segments = vec![EditSegment {
            src_start_ms: 0,
            src_end_ms: clamped_dur,
            dst_start_ms: 0,
        }];
        let mut output_len = clamped_dur;
        for edit in edits {
            segments = apply_edit_to_segments(&segments, edit);
            output_len = apply_edit_to_output_len(output_len, edit);
        }
        Self {
            segments,
            output_len,
        }
    }

    /// The kept pieces, in file order.
    #[must_use]
    pub fn segments(&self) -> &[EditSegment] {
        &self.segments
    }

    /// Length of the rendered file, or `None` when it is open-ended.
    #[must_use]
    pub fn output_length_ms(&self) -> Option<u64> {
        self.output_len
    }

    /// Whether the edits change any time (a kept, cut or inserted range).
    #[must_use]
    pub fn has_structural_edits(edits: &[MediaEdit]) -> bool {
        edits.iter().any(|edit| {
            matches!(
                edit,
                MediaEdit::KeepRange { .. }
                    | MediaEdit::CutRange { .. }
                    | MediaEdit::InsertSilence { .. }
            )
        })
    }

    /// Convert a file-time position to rendered-file time. `None` when
    /// the position is inside a removed part or past the end of a finite
    /// rendered file. The end of the last kept piece maps to the output
    /// length, so a position exactly at the rendered end is valid.
    #[must_use]
    pub fn file_to_output_ms(&self, file_ms: u64) -> Option<u64> {
        for seg in &self.segments {
            if file_ms < seg.src_start_ms {
                return None;
            }
            match seg.src_end_ms {
                Some(end) if file_ms >= end => {
                    if file_ms == end && std::ptr::eq(seg, self.segments.last().unwrap_or(seg)) {
                        return seg.dst_end_ms();
                    }
                }
                _ => {
                    return Some(
                        seg.dst_start_ms
                            .saturating_add(file_ms.saturating_sub(seg.src_start_ms)),
                    );
                }
            }
        }
        None
    }

    /// Convert a fractional file-time position, keeping the fraction.
    /// Membership is judged on the position as given: a fraction inside
    /// a removed part is removed, one exactly at a removed part's end is
    /// kept, and the rendered end itself maps to the output length.
    #[must_use]
    pub fn file_to_output_f64(&self, file_ms: f64) -> Option<f64> {
        if !file_ms.is_finite() || file_ms < 0.0 {
            return None;
        }
        for seg in &self.segments {
            let src_start = seg.src_start_ms as f64;
            if file_ms < src_start {
                return None;
            }
            match seg.src_end_ms {
                Some(end) => {
                    let end_f = end as f64;
                    if file_ms < end_f {
                        return Some(seg.dst_start_ms as f64 + (file_ms - src_start));
                    }
                    if file_ms == end_f && std::ptr::eq(seg, self.segments.last().unwrap_or(seg)) {
                        return seg.dst_end_ms().map(|end_ms| end_ms as f64);
                    }
                }
                None => {
                    return Some(seg.dst_start_ms as f64 + (file_ms - src_start));
                }
            }
        }
        None
    }

    /// The rendered-file interval of `[start_ms, end_ms)` in file time:
    /// the kept pieces joined, so a span over a removed part shortens by
    /// the removed overlap and a span wholly removed leaves nothing.
    /// `None` when nothing of the span survives or it is empty.
    #[must_use]
    pub fn span_to_output_ms(&self, start_ms: u64, end_ms: u64) -> Option<(u64, u64)> {
        if end_ms <= start_ms {
            return None;
        }
        let mut first: Option<u64> = None;
        let mut last: Option<u64> = None;
        for seg in &self.segments {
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
}

/// Map one file-time position through a whole [`MediaEdit`] list (see
/// [`EditTimeMap`]). The pure function behind every cue retime.
#[must_use]
pub fn map_file_ms_through_edits(
    edits: &[MediaEdit],
    duration_ms: Option<u64>,
    file_ms: u64,
) -> Option<u64> {
    EditTimeMap::new(edits, duration_ms).file_to_output_ms(file_ms)
}

/// Apply one structural edit to the running pieces. Each edit's times
/// are in the running clip (rendered-file coordinates so far), exactly
/// as `validate_media_edits` checks them.
fn apply_edit_to_segments(segments: &[EditSegment], edit: &MediaEdit) -> Vec<EditSegment> {
    match *edit {
        MediaEdit::KeepRange { start_ms, end_ms } => {
            if end_ms <= start_ms {
                return segments.to_vec();
            }
            let mut out = Vec::new();
            for seg in segments {
                let seg_dst_end = seg.dst_end_ms();
                let overlap_start = start_ms.max(seg.dst_start_ms);
                let overlap_end = seg_dst_end.map_or(end_ms, |end| end.min(end_ms));
                if overlap_start < overlap_end {
                    let src_offset = overlap_start.saturating_sub(seg.dst_start_ms);
                    out.push(EditSegment {
                        src_start_ms: seg.src_start_ms.saturating_add(src_offset),
                        src_end_ms: Some(
                            seg.src_start_ms
                                .saturating_add(overlap_end.saturating_sub(seg.dst_start_ms)),
                        ),
                        dst_start_ms: overlap_start.saturating_sub(start_ms),
                    });
                }
            }
            out
        }
        MediaEdit::CutRange { start_ms, end_ms } => {
            if end_ms <= start_ms {
                return segments.to_vec();
            }
            let removed_len = end_ms.saturating_sub(start_ms);
            let mut out = Vec::new();
            for seg in segments {
                let seg_dst_end = seg.dst_end_ms();
                // Piece before the cut, unchanged.
                let left_end = seg_dst_end.map_or(Some(start_ms), |end| Some(end.min(start_ms)));
                if seg.dst_start_ms < start_ms
                    && let Some(left_end) = left_end
                    && seg.dst_start_ms < left_end
                {
                    out.push(EditSegment {
                        src_start_ms: seg.src_start_ms,
                        src_end_ms: Some(
                            seg.src_start_ms
                                .saturating_add(left_end.saturating_sub(seg.dst_start_ms)),
                        ),
                        dst_start_ms: seg.dst_start_ms,
                    });
                }
                // Piece after the cut, shifted back by the removed span.
                let right_start = end_ms.max(seg.dst_start_ms);
                let survives_after = match seg_dst_end {
                    Some(end) => right_start < end,
                    None => true,
                };
                if survives_after && seg_dst_end.is_none_or(|end| right_start < end) {
                    let src_offset = right_start.saturating_sub(seg.dst_start_ms);
                    out.push(EditSegment {
                        src_start_ms: seg.src_start_ms.saturating_add(src_offset),
                        src_end_ms: seg.src_end_ms,
                        dst_start_ms: right_start.saturating_sub(removed_len),
                    });
                }
            }
            out
        }
        MediaEdit::InsertSilence { at_ms, duration_ms } => {
            if duration_ms == 0 {
                return segments.to_vec();
            }
            let mut out = Vec::new();
            for seg in segments {
                let seg_dst_end = seg.dst_end_ms();
                let crosses = seg.dst_start_ms < at_ms && seg_dst_end.is_none_or(|end| at_ms < end);
                if crosses {
                    let offset = at_ms.saturating_sub(seg.dst_start_ms);
                    out.push(EditSegment {
                        src_start_ms: seg.src_start_ms,
                        src_end_ms: Some(seg.src_start_ms.saturating_add(offset)),
                        dst_start_ms: seg.dst_start_ms,
                    });
                    out.push(EditSegment {
                        src_start_ms: seg.src_start_ms.saturating_add(offset),
                        src_end_ms: seg.src_end_ms,
                        dst_start_ms: at_ms.saturating_add(duration_ms),
                    });
                } else if seg.dst_start_ms >= at_ms {
                    out.push(EditSegment {
                        dst_start_ms: seg.dst_start_ms.saturating_add(duration_ms),
                        ..*seg
                    });
                } else {
                    out.push(*seg);
                }
            }
            out
        }
        MediaEdit::FadeIn { .. }
        | MediaEdit::FadeOut { .. }
        | MediaEdit::Volume { .. }
        | MediaEdit::Crop { .. } => segments.to_vec(),
    }
}

/// Update the running rendered length across one structural edit so
/// trailing `InsertSilence` and `KeepRange` inside inserted silence are
/// accounted for even when no source segment spans them.
fn apply_edit_to_output_len(output_len: Option<u64>, edit: &MediaEdit) -> Option<u64> {
    match *edit {
        MediaEdit::KeepRange { start_ms, end_ms } => {
            if end_ms <= start_ms {
                return output_len;
            }
            match output_len {
                Some(cur) => {
                    let eff_start = start_ms.min(cur);
                    let eff_end = end_ms.min(cur);
                    Some(eff_end.saturating_sub(eff_start))
                }
                None => Some(end_ms.saturating_sub(start_ms)),
            }
        }
        MediaEdit::CutRange { start_ms, end_ms } => {
            if end_ms <= start_ms {
                return output_len;
            }
            output_len.map(|cur| {
                let eff_start = start_ms.min(cur);
                let eff_end = end_ms.min(cur);
                cur.saturating_sub(eff_end.saturating_sub(eff_start))
            })
        }
        MediaEdit::InsertSilence { at_ms, duration_ms } => {
            if duration_ms == 0 {
                return output_len;
            }
            output_len.map(|cur| {
                if at_ms <= cur {
                    cur.saturating_add(duration_ms)
                } else {
                    cur
                }
            })
        }
        MediaEdit::FadeIn { .. }
        | MediaEdit::FadeOut { .. }
        | MediaEdit::Volume { .. }
        | MediaEdit::Crop { .. } => output_len,
    }
}

fn check_crop(rect: CropRect, index: usize) -> Result<(), String> {
    let values = [rect.x, rect.y, rect.w, rect.h];
    if !values.iter().all(|v| v.is_finite()) {
        return Err(format!("edit #{index} (crop) values must be finite"));
    }
    if !(0.0..=1.0).contains(&rect.x)
        || !(0.0..=1.0).contains(&rect.y)
        || !(0.0..=1.0).contains(&rect.w)
        || !(0.0..=1.0).contains(&rect.h)
    {
        return Err(format!(
            "edit #{index} (crop) coordinates must be fractions in 0.0..=1.0"
        ));
    }
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return Err(format!("edit #{index} (crop) w and h must be > 0.0"));
    }
    if rect.x + rect.w > 1.000_001 || rect.y + rect.h > 1.000_001 {
        return Err(format!(
            "edit #{index} (crop) runs past the source (x + w and y + h must be <= 1.0)"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(start_ms: u64, end_ms: u64) -> MediaEdit {
        MediaEdit::CutRange { start_ms, end_ms }
    }

    #[test]
    fn m109_b3_edit_map_seeded_trim_and_cuts_stack() {
        // Reverse file-time order, as the editors seed trim and cuts.
        let edits = vec![cut(8000, 10_000), cut(2000, 4000), cut(0, 1000)];
        let map = EditTimeMap::new(&edits, Some(10_000));
        assert_eq!(map.output_length_ms(), Some(5000));
        assert_eq!(map.file_to_output_ms(1500), Some(500));
        assert_eq!(map.file_to_output_ms(2000), None);
        assert_eq!(map.file_to_output_ms(3999), None);
        assert_eq!(map.file_to_output_ms(4000), Some(1000));
        assert_eq!(map.file_to_output_ms(5000), Some(2000));
        assert_eq!(map.file_to_output_ms(8000), Some(5000));
        assert_eq!(map.file_to_output_ms(8001), None);
        assert_eq!(
            map_file_ms_through_edits(&edits, Some(10_000), 5000),
            Some(2000)
        );
        assert_eq!(map.span_to_output_ms(1500, 5500), Some((500, 2500)));
        assert_eq!(map.span_to_output_ms(2500, 3500), None);
    }

    #[test]
    fn m109_b3_edit_map_keep_range_and_insert_silence() {
        let edits = vec![
            MediaEdit::KeepRange {
                start_ms: 1000,
                end_ms: 8000,
            },
            MediaEdit::InsertSilence {
                at_ms: 2000,
                duration_ms: 500,
            },
            cut(4000, 5000),
        ];
        let map = EditTimeMap::new(&edits, Some(10_000));
        assert_eq!(map.output_length_ms(), Some(6500));
        assert_eq!(map.file_to_output_ms(1000), Some(0));
        // A position exactly at the insertion point moves after it.
        assert_eq!(map.file_to_output_ms(3000), Some(2500));
        assert_eq!(map.file_to_output_ms(4500), None);
        assert_eq!(map.file_to_output_ms(6000), Some(4500));
        assert_eq!(map.file_to_output_f64(5999.5), Some(4499.5));
    }

    #[test]
    fn m109_b3_edit_map_tolerates_hostile_edits() {
        let hostile = vec![
            cut(u64::MAX, 0),
            MediaEdit::KeepRange {
                start_ms: 0,
                end_ms: u64::MAX,
            },
            MediaEdit::InsertSilence {
                at_ms: u64::MAX,
                duration_ms: u64::MAX,
            },
            cut(0, u64::MAX),
        ];
        for duration_ms in [None, Some(0), Some(10_000), Some(u64::MAX)] {
            let map = EditTimeMap::new(&hostile, duration_ms);
            for probe in [0u64, 1, 5000, u64::MAX] {
                let _ = map.file_to_output_ms(probe);
                let _ = map.span_to_output_ms(0, probe);
            }
            for probe in [f64::NAN, f64::INFINITY, -1.0, 1.0e30] {
                assert_eq!(map.file_to_output_f64(probe), None, "{probe}");
            }
        }
        // Nothing kept: every position is gone, output length is 0.
        let empty = EditTimeMap::new(&[cut(0, 10_000)], Some(10_000));
        assert_eq!(empty.output_length_ms(), Some(0));
        assert_eq!(empty.file_to_output_ms(0), None);
        // No structural edits: identity over the known file.
        let plain = EditTimeMap::new(
            &[MediaEdit::FadeIn {
                start_ms: 0,
                end_ms: 1000,
            }],
            Some(10_000),
        );
        assert_eq!(plain.file_to_output_ms(5000), Some(5000));
        assert_eq!(plain.file_to_output_ms(10_000), Some(10_000));
        assert_eq!(plain.file_to_output_ms(10_001), None);
    }

    #[test]
    fn m109_b3_caption_retime_through_edits_and_map() {
        let vtt = b"WEBVTT\n\n00:05.000 --> 00:06.000\nKept\n\n00:02.500 --> 00:03.500\nGone\n";
        let edits = vec![cut(8000, 10_000), cut(2000, 4000), cut(0, 1000)];
        let through_edits = String::from_utf8_lossy(&crate::retime_webvtt_through_edits(
            vtt,
            &edits,
            Some(10_000),
        ))
        .into_owned();
        assert!(
            through_edits.contains("00:02.000 --> 00:03.000"),
            "{through_edits}"
        );
        assert!(!through_edits.contains("Gone"), "{through_edits}");
        let map = crate::ClipMap::new(
            Some(crate::Trim {
                start_ms: 1000,
                end_ms: Some(8000),
            }),
            &[crate::MediaCut {
                start_ms: 2000,
                end_ms: 4000,
            }],
            Some(10_000),
        );
        let through_map = String::from_utf8_lossy(&crate::retime_webvtt(vtt, &map)).into_owned();
        assert_eq!(through_map, through_edits);
    }

    #[test]
    fn m109_b3_caption_retime_promotes_to_hours_past_60_minutes() {
        let vtt = b"WEBVTT\n\n59:30.000 --> 59:45.000\nLate cue\n";
        let edits = vec![MediaEdit::InsertSilence {
            at_ms: 0,
            duration_ms: 60_000,
        }];
        let shifted = crate::retime_webvtt_through_edits(vtt, &edits, Some(3_600_000));
        let shifted_text = String::from_utf8_lossy(&shifted);
        assert!(
            shifted_text.contains("01:00:30.000 --> 01:00:45.000"),
            "{shifted_text}"
        );
        // Round-trips cleanly through WebVTT parsing & retiming.
        let round_trip = crate::retime_webvtt_through_edits(&shifted, &[], None);
        assert_eq!(
            String::from_utf8_lossy(&round_trip),
            shifted_text,
            "promoted hours timestamp must parse and round-trip cleanly"
        );
    }

    #[test]
    fn m109_b3_edit_map_trailing_silence_updates_output_length_and_transcript() {
        let edits = vec![MediaEdit::InsertSilence {
            at_ms: 10_000,
            duration_ms: 2_000,
        }];
        let map = EditTimeMap::new(&edits, Some(10_000));
        assert_eq!(map.output_length_ms(), Some(12_000));

        // Keeping a range inside trailing inserted silence still has that range's length.
        let keep_in_silence = EditTimeMap::new(
            &[
                MediaEdit::InsertSilence {
                    at_ms: 10_000,
                    duration_ms: 2_000,
                },
                MediaEdit::KeepRange {
                    start_ms: 10_500,
                    end_ms: 11_500,
                },
            ],
            Some(10_000),
        );
        assert_eq!(keep_in_silence.output_length_ms(), Some(1_000));

        let transcript = crate::Transcript {
            schema_version: 1,
            model: "m".to_owned(),
            aligner: None,
            language: "en".to_owned(),
            duration_ms: 10_000,
            words: vec![crate::TranscriptWord {
                text: "hello".to_owned(),
                start_ms: 1_000,
                end_ms: 1_500,
                confidence: Some(1.0),
            }],
        };
        let retimed = crate::retime_transcript(&transcript, &map);
        assert_eq!(retimed.duration_ms, 12_000);
        assert_eq!(retimed.words.len(), 1);
        assert_eq!(retimed.words[0].start_ms, 1_000);
    }
}
