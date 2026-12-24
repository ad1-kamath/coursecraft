//! The one time map for a trimmed, cut audio or video clip.
//!
//! Two clocks describe a clip. *File time* is a position in the original
//! media file. *Clip time* is the position the learner hears and sees:
//! the trim start is 0 and removed parts take no time. [`Trim`], cuts and
//! splits are stored in file time. This module is the only place that
//! converts between the clocks; every other crate asks it.
//!
//! Ranges are half-open, `[start_ms, end_ms)`. A position exactly at a
//! cut's start is removed; a position exactly at its end is kept.

use crate::{MAX_TRIM_MS, MediaCut, Object, ObjectKind, Trim};

/// One kept part of a clip, in file time. `end_ms` is `None` only for the
/// last part of a clip whose file length is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaRange {
    pub start_ms: u64,
    pub end_ms: Option<u64>,
}

impl MediaRange {
    /// Length of this part in milliseconds, or `None` when it is open-ended.
    #[must_use]
    pub fn len_ms(self) -> Option<u64> {
        self.end_ms.map(|end| end.saturating_sub(self.start_ms))
    }
}

/// Trim, cuts and file length turned into kept and removed parts, with
/// conversions between file time and clip time.
///
/// Construction tolerates any input: times are clamped to
/// [`MAX_TRIM_MS`], to the trim window and to the file length, cuts are
/// sorted and merged when they overlap or touch, and empty or reversed
/// cuts are ignored. A cut that touches the effective start or end moves
/// that start or end. Queries never allocate and never overflow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipMap {
    window_start_ms: u64,
    window_end_ms: Option<u64>,
    kept: Vec<MediaRange>,
    removed: Vec<MediaCut>,
}

fn clamp_time(value: u64) -> u64 {
    value.min(MAX_TRIM_MS)
}

impl ClipMap {
    /// Build the map for `trim` and `cuts` over a file of `file_ms`
    /// milliseconds (`None` when the file length is unknown, which leaves
    /// the last kept part open-ended).
    #[must_use]
    pub fn new(trim: Option<Trim>, cuts: &[MediaCut], file_ms: Option<u64>) -> Self {
        let window_start_ms = trim.map_or(0, |t| clamp_time(t.start_ms));
        let trim_end_ms = trim.and_then(|t| t.end_ms).map(clamp_time);
        let file_end_ms = file_ms.map(clamp_time);
        let mut window_end_ms = match (trim_end_ms, file_end_ms) {
            (Some(end), Some(file)) => Some(end.min(file)),
            (Some(end), None) => Some(end),
            (None, Some(file)) => Some(file),
            (None, None) => None,
        };
        if let Some(end) = window_end_ms
            && end < window_start_ms
        {
            window_end_ms = Some(window_start_ms);
        }

        let mut removed: Vec<MediaCut> = Vec::new();
        for cut in cuts {
            if cut.end_ms <= cut.start_ms {
                continue;
            }
            let start_ms = clamp_time(cut.start_ms).max(window_start_ms);
            let mut end_ms = clamp_time(cut.end_ms);
            if let Some(window_end) = window_end_ms {
                end_ms = end_ms.min(window_end);
            }
            if start_ms < end_ms {
                removed.push(MediaCut { start_ms, end_ms });
            }
        }
        removed.sort();
        // Merge overlapping or touching cuts.
        let mut merged: Vec<MediaCut> = Vec::with_capacity(removed.len());
        for cut in removed {
            match merged.last_mut() {
                Some(last) if cut.start_ms <= last.end_ms => {
                    if cut.end_ms > last.end_ms {
                        last.end_ms = cut.end_ms;
                    }
                }
                _ => merged.push(cut),
            }
        }

        let mut kept: Vec<MediaRange> = Vec::with_capacity(merged.len().saturating_add(1));
        let mut cursor = window_start_ms;
        for cut in &merged {
            if cursor < cut.start_ms {
                kept.push(MediaRange {
                    start_ms: cursor,
                    end_ms: Some(cut.start_ms),
                });
            }
            if cut.end_ms > cursor {
                cursor = cut.end_ms;
            }
        }
        match window_end_ms {
            Some(window_end) => {
                if cursor < window_end {
                    kept.push(MediaRange {
                        start_ms: cursor,
                        end_ms: Some(window_end),
                    });
                }
            }
            None => {
                kept.push(MediaRange {
                    start_ms: cursor,
                    end_ms: None,
                });
            }
        }

        Self {
            window_start_ms,
            window_end_ms,
            kept,
            removed: merged,
        }
    }

    /// The kept parts of the clip, in file-time order. Together with
    /// [`Self::removed_parts`] they cover the trim window exactly once.
    #[must_use]
    pub fn kept_parts(&self) -> &[MediaRange] {
        &self.kept
    }

    /// The removed parts inside the trim window, in file-time order,
    /// merged so neighbours never overlap or touch.
    #[must_use]
    pub fn removed_parts(&self) -> &[MediaCut] {
        &self.removed
    }

    /// First kept position in file time: the trim start, moved forward
    /// when a cut touches it. The window start when nothing is kept.
    #[must_use]
    pub fn effective_start_ms(&self) -> u64 {
        self.kept
            .first()
            .map_or(self.window_start_ms, |part| part.start_ms)
    }

    /// Last kept end in file time, or `None` when the clip runs to the
    /// end of a file of unknown length. A cut that touches the trim end
    /// moves this back.
    #[must_use]
    pub fn effective_end_ms(&self) -> Option<u64> {
        match self.kept.last() {
            Some(part) => part.end_ms,
            None => self.window_end_ms,
        }
    }

    /// Start of the trim window in file time, before any cut.
    #[must_use]
    pub fn window_start_ms(&self) -> u64 {
        self.window_start_ms
    }

    /// End of the trim window in file time, or `None` when it runs to the
    /// end of a file of unknown length.
    #[must_use]
    pub fn window_end_ms(&self) -> Option<u64> {
        self.window_end_ms
    }

    /// Length of the clip in clip time, or `None` when it is open-ended.
    #[must_use]
    pub fn clip_length_ms(&self) -> Option<u64> {
        let mut total: u64 = 0;
        for part in &self.kept {
            total = total.saturating_add(part.len_ms()?);
        }
        Some(total)
    }

    /// Whether no part is removed: the clip plays exactly as its trim
    /// alone describes.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        self.removed.is_empty()
    }

    /// Convert a file-time position to clip time.
    ///
    /// `None` when the position is before the effective start, inside a
    /// removed part, or past the end of a finite clip. The effective end
    /// itself maps to the clip length, so the end of the last kept part
    /// is a valid position.
    #[must_use]
    pub fn file_to_clip_ms(&self, file_ms: u64) -> Option<u64> {
        let mut clip_ms = 0u64;
        for part in &self.kept {
            if file_ms < part.start_ms {
                return None;
            }
            match part.end_ms {
                Some(end) if file_ms >= end => {
                    if file_ms == end && part_is_last(self, part) {
                        // The end of the whole clip.
                        return self.clip_length_ms();
                    }
                    clip_ms = clip_ms.saturating_add(end.saturating_sub(part.start_ms));
                }
                _ => {
                    return Some(clip_ms.saturating_add(file_ms.saturating_sub(part.start_ms)));
                }
            }
        }
        // Nothing kept: only the window end (the effective end) maps,
        // to the empty clip's length, 0.
        if self.kept.is_empty() && self.window_end_ms == Some(file_ms) {
            return Some(0);
        }
        None
    }

    /// Convert a fractional file-time position to clip time, keeping the
    /// fraction. `None` when the position is not finite or negative,
    /// inside a removed part, before the effective start, or past the
    /// end of a finite clip. Membership is judged on the position as
    /// given, so a fraction inside a removed part is still removed and
    /// one at a cut's end is still kept.
    #[must_use]
    pub fn file_to_clip_f64(&self, file_ms: f64) -> Option<f64> {
        if !file_ms.is_finite() || file_ms < 0.0 {
            return None;
        }
        if self.removed_at_f64(file_ms).is_some() {
            return None;
        }
        if self
            .effective_end_ms()
            .is_some_and(|end| file_ms > end as f64)
        {
            return None;
        }
        let whole_ms = file_ms.floor();
        #[allow(clippy::cast_sign_loss)]
        let whole = if whole_ms >= u64::MAX as f64 {
            u64::MAX
        } else {
            whole_ms as u64
        };
        let clip_whole = self.file_to_clip_ms(whole)?;
        Some(clip_whole as f64 + (file_ms - whole_ms))
    }

    /// Like [`Self::file_to_clip_ms`], but a position inside a removed
    /// part (or before the clip) snaps forward to the next kept position
    /// in clip time. A removed part with no kept part after it snaps to
    /// the end of the clip. A position past a finite end snaps to that
    /// end. Always `Some` for a map built by [`Self::new`].
    #[must_use]
    pub fn file_to_clip_snapped_ms(&self, file_ms: u64) -> Option<u64> {
        if let Some(clip_ms) = self.file_to_clip_ms(file_ms) {
            return Some(clip_ms);
        }
        if file_ms < self.effective_start_ms() {
            // Before the clip (including before the trim window, or in a
            // cut that touches the start): the next kept position is 0.
            return Some(0);
        }
        // Inside a removed part, or past the end: the clip time at the
        // end of the removed part holding `file_ms`, which is the start
        // of the next kept part; with none after it, the clip end.
        for part in &self.kept {
            if part.start_ms > file_ms {
                // `file_ms` sits in the removed part before this part.
                return self.file_to_clip_ms(part.start_ms);
            }
        }
        match self.clip_length_ms() {
            Some(length) => Some(length),
            None => {
                // Open-ended: `file_ms` is inside a kept part or beyond
                // every finite boundary, so the plain conversion above
                // would have answered; this is only a safe fallback.
                self.file_to_clip_ms(file_ms).or_else(|| {
                    self.kept
                        .last()
                        .and_then(|part| self.file_to_clip_ms(part.start_ms))
                })
            }
        }
    }

    /// Convert a clip-time position to file time.
    ///
    /// At a join between kept parts this gives the start of the later
    /// part. The clip length itself gives the effective end. `None` when
    /// `clip_ms` is past the end of a finite clip.
    #[must_use]
    pub fn clip_to_file_ms(&self, clip_ms: u64) -> Option<u64> {
        let mut acc = 0u64;
        for part in &self.kept {
            match part.end_ms {
                Some(end) => {
                    let len = end.saturating_sub(part.start_ms);
                    let part_end_clip = acc.saturating_add(len);
                    if clip_ms < part_end_clip {
                        return Some(part.start_ms.saturating_add(clip_ms.saturating_sub(acc)));
                    }
                    acc = part_end_clip;
                }
                None => {
                    return Some(part.start_ms.saturating_add(clip_ms.saturating_sub(acc)));
                }
            }
        }
        if clip_ms == acc
            && let Some(end) = self.effective_end_ms()
        {
            return Some(end);
        }
        None
    }

    /// The removed part containing `file_ms` (`start_ms <= file_ms <
    /// end_ms`), if any. A position exactly at a cut's end is kept, so
    /// it is not inside that cut.
    #[must_use]
    pub fn removed_at(&self, file_ms: u64) -> Option<MediaCut> {
        self.removed
            .iter()
            .find(|cut| cut.start_ms <= file_ms && file_ms < cut.end_ms)
            .copied()
    }

    /// The removed part containing a fractional file position, if any.
    /// A non-finite or negative position is never inside a removed part.
    /// Cut bounds are whole milliseconds, so comparing the position as
    /// given keeps half-open membership exact at each bound.
    #[must_use]
    pub fn removed_at_f64(&self, file_ms: f64) -> Option<MediaCut> {
        if !file_ms.is_finite() || file_ms < 0.0 {
            return None;
        }
        self.removed
            .iter()
            .find(|cut| (cut.start_ms as f64) <= file_ms && file_ms < (cut.end_ms as f64))
            .copied()
    }

    /// The first removed part that has not ended by `file_ms`: the part
    /// containing `file_ms`, or the next one after it, if any.
    #[must_use]
    pub fn next_removed(&self, file_ms: u64) -> Option<MediaCut> {
        self.removed
            .iter()
            .find(|cut| file_ms < cut.end_ms)
            .copied()
    }
}

fn part_is_last(map: &ClipMap, part: &MediaRange) -> bool {
    // Kept parts are never equal neighbours built by `new` (each is
    // followed by a removed part or the window end), so identity by
    // value against the last part is exact here.
    map.kept.last() == Some(part)
}

impl Object {
    /// The time map of this object's clip: its trim and cuts over a file
    /// of `file_ms` milliseconds (`None` when the length is unknown).
    /// `None` for objects that are not audio or video.
    #[must_use]
    pub fn clip_map(&self, file_ms: Option<u64>) -> Option<ClipMap> {
        match &self.kind {
            ObjectKind::Audio { trim, cuts, .. } => Some(ClipMap::new(*trim, cuts, file_ms)),
            ObjectKind::Video { trim, cuts, .. } => Some(ClipMap::new(*trim, cuts, file_ms)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(start_ms: u64, end_ms: u64) -> MediaCut {
        MediaCut { start_ms, end_ms }
    }

    fn trim(start_ms: u64, end_ms: Option<u64>) -> Option<Trim> {
        Some(Trim { start_ms, end_ms })
    }

    /// Tiny seeded generator (xorshift64) so the property-style tests are
    /// deterministic without a new crate.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }

        fn below(&mut self, bound: u64) -> u64 {
            if bound == 0 { 0 } else { self.next() % bound }
        }
    }

    #[test]
    fn m109_s1_plain_clip_without_cuts_is_unchanged() {
        let map = ClipMap::new(trim(2000, Some(9500)), &[], Some(20_000));
        assert!(map.is_plain());
        assert_eq!(map.effective_start_ms(), 2000);
        assert_eq!(map.effective_end_ms(), Some(9500));
        assert_eq!(map.clip_length_ms(), Some(7500));
        assert_eq!(map.file_to_clip_ms(2000), Some(0));
        assert_eq!(map.file_to_clip_ms(9499), Some(7499));
        assert_eq!(map.file_to_clip_ms(9500), Some(7500));
        assert_eq!(map.clip_to_file_ms(0), Some(2000));
        assert_eq!(map.clip_to_file_ms(7500), Some(9500));
        assert_eq!(map.clip_to_file_ms(7501), None);
    }

    #[test]
    fn m109_s1_cut_removes_half_open_range_and_joins() {
        let map = ClipMap::new(None, &[cut(3000, 5000)], Some(10_000));
        assert!(!map.is_plain());
        assert_eq!(map.clip_length_ms(), Some(8000));
        assert_eq!(map.file_to_clip_ms(2999), Some(2999));
        // A cue exactly at a cut's start is removed.
        assert_eq!(map.file_to_clip_ms(3000), None);
        assert_eq!(map.file_to_clip_ms(4999), None);
        assert_eq!(map.file_to_clip_snapped_ms(3000), Some(3000));
        // A cue exactly at a cut's end is kept and fires.
        assert_eq!(map.file_to_clip_ms(5000), Some(3000));
        // At the join, clip time gives the start of the later part.
        assert_eq!(map.clip_to_file_ms(3000), Some(5000));
        assert_eq!(map.removed_at(3000), Some(cut(3000, 5000)));
        assert_eq!(map.removed_at(5000), None);
        assert_eq!(map.next_removed(0), Some(cut(3000, 5000)));
        assert_eq!(map.next_removed(5000), None);
    }

    #[test]
    fn m109_s1_cut_touching_trim_edges_moves_effective_edges() {
        let map = ClipMap::new(
            trim(1000, Some(9000)),
            &[cut(0, 2000), cut(8000, 20_000)],
            Some(20_000),
        );
        assert_eq!(map.effective_start_ms(), 2000);
        assert_eq!(map.effective_end_ms(), Some(8000));
        assert_eq!(map.clip_length_ms(), Some(6000));
        assert_eq!(map.file_to_clip_ms(2000), Some(0));
        assert_eq!(map.clip_to_file_ms(6000), Some(8000));
    }

    #[test]
    fn m109_s1_map_tolerates_hostile_input_without_panicking() {
        let hostile = [
            cut(0, 0),
            cut(5000, 1000),
            cut(u64::MAX, u64::MAX),
            cut(0, u64::MAX),
            cut(7000, 6000),
        ];
        for file_ms in [None, Some(0), Some(1), Some(u64::MAX)] {
            for trim_value in [
                None,
                trim(0, None),
                trim(u64::MAX, Some(u64::MAX)),
                trim(5000, Some(1000)),
                trim(5000, Some(5000)),
            ] {
                let map = ClipMap::new(trim_value, &hostile, file_ms);
                // Queries at hostile positions must answer, never overflow.
                for probe in [0u64, 1, 5000, u64::MAX] {
                    let _ = map.file_to_clip_ms(probe);
                    let _ = map.file_to_clip_snapped_ms(probe);
                    let _ = map.clip_to_file_ms(probe);
                    let _ = map.removed_at(probe);
                    let _ = map.next_removed(probe);
                }
            }
        }
        // A whole-window cut leaves nothing kept, in a finite window.
        let map = ClipMap::new(trim(1000, Some(2000)), &[cut(0, 3000)], Some(10_000));
        assert!(map.kept_parts().is_empty());
        assert_eq!(map.clip_length_ms(), Some(0));
        assert_eq!(map.file_to_clip_snapped_ms(1500), Some(0));
        assert_eq!(map.clip_to_file_ms(0), Some(2000));
        assert_eq!(map.file_to_clip_ms(2000), Some(0));
    }

    #[test]
    fn m109_s1_open_ended_last_part_has_no_clip_length() {
        let map = ClipMap::new(trim(1000, None), &[cut(3000, 4000)], None);
        assert_eq!(map.clip_length_ms(), None);
        assert_eq!(map.effective_end_ms(), None);
        assert_eq!(
            map.kept_parts().last(),
            Some(&MediaRange {
                start_ms: 4000,
                end_ms: None
            })
        );
        assert_eq!(map.file_to_clip_ms(1_000_000), Some(998_000));
        assert_eq!(map.clip_to_file_ms(998_000), Some(1_000_000));
    }

    #[test]
    fn m109_s1_overlapping_and_touching_cuts_merge() {
        let map = ClipMap::new(
            None,
            &[cut(5000, 7000), cut(1000, 3000), cut(2500, 5000)],
            Some(10_000),
        );
        assert_eq!(map.removed_parts(), &[cut(1000, 7000)]);
        assert_eq!(map.clip_length_ms(), Some(4000));
    }

    #[test]
    fn m109_s1_cut_past_file_end_is_clamped() {
        let map = ClipMap::new(None, &[cut(8000, 99_000)], Some(10_000));
        assert_eq!(map.removed_parts(), &[cut(8000, 10_000)]);
        // The cut touches the end, so the effective end moves back to it.
        assert_eq!(map.effective_end_ms(), Some(8000));
        assert_eq!(map.window_end_ms(), Some(10_000));
        assert_eq!(map.clip_length_ms(), Some(8000));
        assert_eq!(map.file_to_clip_snapped_ms(9000), Some(8000));
    }

    #[test]
    fn m109_s1_properties_hold_for_seeded_random_maps() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        for _ in 0..400 {
            let file_len = 1 + rng.below(50_000);
            let trim_start = rng.below(file_len);
            let trim_end = trim_start + rng.below(file_len.saturating_sub(trim_start) + 1);
            let trim_value = if rng.below(3) == 0 {
                trim(trim_start, None)
            } else {
                trim(trim_start, Some(trim_end))
            };
            let use_file = rng.below(3) != 0;
            let file_ms = use_file.then_some(file_len);
            let mut cuts = Vec::new();
            for _ in 0..rng.below(6) {
                let start = rng.below(file_len + 5000);
                let end = start.saturating_add(rng.below(8000));
                cuts.push(cut(start, end));
            }
            let map = ClipMap::new(trim_value, &cuts, file_ms);

            // Kept and removed parts cover the window exactly once:
            // sorted, disjoint, contiguous, and their lengths add up.
            // Collect every finite part (kept and removed) in file-time
            // order: they must tile the window with no gap or overlap.
            // An open-ended last kept part ends the tiling at its start.
            let mut ranges: Vec<(u64, u64)> = Vec::new();
            let mut open_tail = false;
            for part in map.kept_parts() {
                match part.end_ms {
                    Some(end) => ranges.push((part.start_ms, end)),
                    None => open_tail = true,
                }
            }
            for removed in map.removed_parts() {
                ranges.push((removed.start_ms, removed.end_ms));
            }
            ranges.sort_unstable();
            let mut cursor = map.window_start_ms();
            for (start, end) in &ranges {
                assert_eq!(
                    *start, cursor,
                    "gap or overlap at {cursor}: trim {trim_value:?} cuts {cuts:?} file {file_ms:?}"
                );
                assert!(*end > *start);
                cursor = *end;
            }
            match map.window_end_ms() {
                Some(window_end) => {
                    assert!(!open_tail);
                    assert_eq!(cursor, window_end.max(map.window_start_ms()));
                }
                None => assert!(open_tail),
            }
            if let Some(length) = map.clip_length_ms() {
                let window_len = map
                    .window_end_ms()
                    .unwrap_or(map.window_start_ms())
                    .saturating_sub(map.window_start_ms());
                let kept_total: u64 = map
                    .kept_parts()
                    .iter()
                    .filter_map(|part| part.len_ms())
                    .fold(0u64, |acc, len| acc.saturating_add(len));
                assert_eq!(length, kept_total);
                let removed_total: u64 = map.removed_parts().iter().fold(0u64, |acc, c| {
                    acc.saturating_add(c.end_ms.saturating_sub(c.start_ms))
                });
                assert_eq!(
                    length.saturating_add(removed_total),
                    window_len,
                    "lengths do not add up: trim {trim_value:?} cuts {cuts:?} file {file_ms:?}"
                );
            }

            // Round trip and monotonicity in both directions.
            let limit = map.clip_length_ms().unwrap_or(60_000);
            let mut previous_file = None;
            for clip_ms in (0..=limit.min(60_000)).step_by(997) {
                let Some(file_ms) = map.clip_to_file_ms(clip_ms) else {
                    continue;
                };
                if let Some(previous) = previous_file {
                    assert!(file_ms >= previous, "clip_to_file decreases at {clip_ms}");
                }
                previous_file = Some(file_ms);
                assert_eq!(
                    map.file_to_clip_ms(file_ms),
                    Some(clip_ms),
                    "round trip failed at clip {clip_ms}: trim {trim_value:?} cuts {cuts:?} file {file_ms:?}"
                );
            }
            let mut previous_clip = None;
            let probe_max = file_ms.unwrap_or(trim_end.max(trim_start));
            for probe in (0..=probe_max.min(60_000)).step_by(991) {
                if let Some(clip_ms) = map.file_to_clip_ms(probe) {
                    if let Some(previous) = previous_clip {
                        assert!(clip_ms >= previous, "file_to_clip decreases at {probe}");
                    }
                    previous_clip = Some(clip_ms);
                }
            }
        }
    }

    #[test]
    fn m109_s9_file_to_clip_f64_keeps_fraction_and_half_open_bounds() {
        let map = ClipMap::new(trim(2000, Some(9500)), &[cut(4000, 6000)], Some(20_000));
        assert_eq!(map.file_to_clip_f64(2000.0), Some(0.0));
        assert_eq!(map.file_to_clip_f64(3999.5), Some(1999.5));
        // Inside the removed part, including just after its start.
        assert_eq!(map.file_to_clip_f64(4000.0), None);
        assert_eq!(map.file_to_clip_f64(4000.25), None);
        assert_eq!(map.file_to_clip_f64(5999.9), None);
        // Exactly at the cut's end is kept and fires at the join.
        assert_eq!(map.file_to_clip_f64(6000.0), Some(2000.0));
        assert_eq!(map.file_to_clip_f64(6000.5), Some(2000.5));
        assert_eq!(map.file_to_clip_f64(9500.0), Some(5500.0));
        // Before the trim start and past the trim end have no clip time.
        assert_eq!(map.file_to_clip_f64(1999.9), None);
        assert_eq!(map.file_to_clip_f64(9500.5), None);
        for hostile in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.5, 1.0e30] {
            assert_eq!(map.file_to_clip_f64(hostile), None, "{hostile}");
        }
        // A plain clip with no trim maps file time to itself.
        let plain = ClipMap::new(None, &[], None);
        assert_eq!(plain.file_to_clip_f64(45000.0), Some(45000.0));
        assert_eq!(plain.file_to_clip_f64(45000.5), Some(45000.5));
        assert_eq!(plain.file_to_clip_f64(0.0), Some(0.0));
    }

    #[test]
    fn m109_s3_removed_at_f64_keeps_half_open_bounds_and_tolerates_hostile() {
        let map = ClipMap::new(None, &[cut(3000, 5000)], Some(10_000));
        assert_eq!(map.removed_at_f64(2999.9), None);
        assert_eq!(map.removed_at_f64(3000.0), Some(cut(3000, 5000)));
        assert_eq!(map.removed_at_f64(4999.9), Some(cut(3000, 5000)));
        assert_eq!(map.removed_at_f64(5000.0), None);
        for hostile in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, -0.5] {
            assert_eq!(map.removed_at_f64(hostile), None);
        }
        assert_eq!(map.removed_at_f64(1.0e30), None);
    }
}
