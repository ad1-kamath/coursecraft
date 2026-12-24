//! Area B break-it hunt: ClipMap against a slow, obviously right model.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::{ClipMap, MediaCut, Trim};

fn cut(start_ms: u64, end_ms: u64) -> MediaCut {
    MediaCut { start_ms, end_ms }
}

fn trim(start_ms: u64, end_ms: Option<u64>) -> Option<Trim> {
    Some(Trim { start_ms, end_ms })
}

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

/// Slow reference over small windows 0..=MAX. Builds the kept/removed
/// millisecond sets by direct definition and derives every query.
struct Slow {
    window_start: u64,
    window_end: Option<u64>,
    kept: Vec<u64>,
    removed: Vec<(u64, u64)>,
}

impl Slow {
    fn new(
        trim: Option<Trim>,
        cuts: &[MediaCut],
        file_ms: Option<u64>,
        _bound: u64,
        limit: u64,
    ) -> Self {
        let clamp = |v: u64| v.min(crate::MAX_TRIM_MS);
        let ws = trim.map_or(0, |t| clamp(t.start_ms));
        let te = trim.and_then(|t| t.end_ms).map(clamp);
        let fe = file_ms.map(clamp);
        let mut we = match (te, fe) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        if let Some(e) = we
            && e < ws
        {
            we = Some(ws);
        }
        let mut rem: Vec<(u64, u64)> = Vec::new();
        for c in cuts {
            if c.end_ms <= c.start_ms {
                continue;
            }
            let s = clamp(c.start_ms).max(ws);
            let mut e = clamp(c.end_ms);
            if let Some(w) = we {
                e = e.min(w);
            }
            if s < e {
                rem.push((s, e));
            }
        }
        rem.sort_unstable();
        rem.dedup();
        // merge touching/overlap
        let mut merged: Vec<(u64, u64)> = Vec::new();
        for (s, e) in rem {
            match merged.last_mut() {
                Some(last) if s <= last.1 => last.1 = last.1.max(e),
                _ => merged.push((s, e)),
            }
        }
        let mut kept = Vec::new();
        let end = we.unwrap_or(limit);
        let mut ms = ws;
        while ms < end {
            if !merged.iter().any(|&(s, e)| s <= ms && ms < e) {
                kept.push(ms);
            }
            ms += 1;
        }
        Self {
            window_start: ws,
            window_end: we,
            kept,
            removed: merged,
        }
    }

    fn clip_length(&self) -> Option<u64> {
        self.window_end?;
        Some(self.kept.len() as u64)
    }

    fn effective_start(&self) -> u64 {
        self.kept.first().copied().unwrap_or(self.window_start)
    }

    fn effective_end(&self) -> Option<u64> {
        let we = self.window_end?;
        Some(self.kept.last().map_or(we, |m| m + 1))
    }

    fn in_removed(&self, ms: u64) -> bool {
        self.removed.iter().any(|&(s, e)| s <= ms && ms < e)
    }

    fn file_to_clip(&self, ms: u64) -> Option<u64> {
        if let Some(pos) = self.kept.iter().position(|&k| k == ms) {
            return Some(pos as u64);
        }
        if let Some(end) = self.effective_end()
            && ms == end
        {
            return self.clip_length();
        }
        None
    }

    fn clip_to_file(&self, clip_ms: u64) -> Option<u64> {
        let len = self.clip_length();
        if let Some(pos) = usize::try_from(clip_ms)
            .ok()
            .filter(|&p| p < self.kept.len())
        {
            return Some(self.kept[pos]);
        }
        if len == Some(clip_ms) {
            return self.effective_end();
        }
        None
    }

    fn snapped(&self, ms: u64) -> Option<u64> {
        if let Some(c) = self.file_to_clip(ms) {
            return Some(c);
        }
        if ms < self.effective_start() {
            return Some(0);
        }
        for &k in &self.kept {
            if k > ms {
                return self.file_to_clip(k);
            }
        }
        self.clip_length()
    }

    fn file_to_clip_f64(&self, x: f64) -> Option<f64> {
        if !x.is_finite() || x < 0.0 {
            return None;
        }
        if self
            .removed
            .iter()
            .any(|&(s, e)| (s as f64) <= x && x < (e as f64))
        {
            return None;
        }
        if self.effective_end().is_some_and(|e| x > e as f64) {
            return None;
        }
        let whole_ms = x.floor();
        let whole = if whole_ms >= u64::MAX as f64 {
            u64::MAX
        } else {
            whole_ms as u64
        };
        let clip_whole = self.file_to_clip(whole)?;
        Some(clip_whole as f64 + (x - whole_ms))
    }
}

#[test]
#[allow(clippy::cognitive_complexity)]
fn huntm109_b_clip_map_matches_slow_model_on_thousands_of_random_maps() {
    let mut rng = Rng(0x1234_5678_9ABC_DEF1);
    for round in 0..3000u64 {
        let bound = 1 + rng.below(120);
        let limit = 1000u64;
        let file_ms = match rng.below(4) {
            0 => None,
            1 => Some(0),
            2 => Some(bound),
            _ => Some(rng.below(bound + 250)),
        };
        let trim_value = match rng.below(5) {
            0 => None,
            1 => trim(rng.below(bound + 250), None),
            2 => trim(rng.below(bound + 250), Some(rng.below(bound + 250))),
            3 => trim(bound, Some(bound + 7)),
            _ => trim(0, Some(bound)),
        };
        let mut cuts = Vec::new();
        for _ in 0..rng.below(7) {
            let s = match rng.below(8) {
                0 => 0,
                1 => bound,
                _ => rng.below(bound + 255),
            };
            let e = match rng.below(8) {
                0 => s,
                1 => s.saturating_add(bound + 50),
                2 => s.saturating_sub(rng.below(30)),
                _ => s.saturating_add(rng.below(bound + 30)),
            };
            cuts.push(MediaCut {
                start_ms: s,
                end_ms: e,
            });
        }
        let map = ClipMap::new(trim_value, &cuts, file_ms);
        let slow = Slow::new(trim_value, &cuts, file_ms, bound, limit);

        // Parts tile the window exactly.
        assert_eq!(map.window_start_ms(), slow.window_start, "round {round}");
        assert_eq!(map.window_end_ms(), slow.window_end, "round {round}");

        let mut kept_ranges: Vec<(u64, Option<u64>)> = Vec::new();
        let mut it = slow.kept.iter().copied().peekable();
        while let Some(first) = it.next() {
            let mut last = first;
            while let Some(&next) = it.peek() {
                if next == last + 1 {
                    last = next;
                    it.next();
                } else {
                    break;
                }
            }
            let end = if slow.window_end.is_none() && last + 1 == limit {
                None
            } else {
                Some(last + 1)
            };
            kept_ranges.push((first, end));
        }
        let map_kept: Vec<(u64, Option<u64>)> = map
            .kept_parts()
            .iter()
            .map(|p| (p.start_ms, p.end_ms))
            .collect();
        // For open-ended maps the slow model only enumerates up to bound+2,
        // so compare the finite parts and the open tail's start.
        if map.window_end_ms().is_none() {
            assert_eq!(
                map_kept.last().map(|p| p.1),
                Some(None),
                "round {round} open tail"
            );
            assert_eq!(
                kept_ranges.last().map(|p| p.0),
                map_kept.last().map(|p| p.0),
                "round {round} open tail start cuts {cuts:?} trim {trim_value:?} file {file_ms:?}"
            );
            let finite_slow: Vec<(u64, Option<u64>)> =
                kept_ranges[..kept_ranges.len().saturating_sub(1)].to_vec();
            if kept_ranges.len() == 1 && kept_ranges[0].1.is_none() {
                assert_eq!(map_kept.len(), 1, "round {round}");
            } else {
                assert_eq!(
                    finite_slow,
                    map_kept[..map_kept.len().saturating_sub(1)].to_vec(),
                    "round {round} finite parts cuts {cuts:?} trim {trim_value:?} file {file_ms:?}"
                );
            }
        } else {
            assert_eq!(
                kept_ranges,
                map_kept.iter().map(|&(s, e)| (s, e)).collect::<Vec<_>>(),
                "round {round} kept parts cuts {cuts:?} trim {trim_value:?} file {file_ms:?}"
            );
        }
        let slow_removed: Vec<MediaCut> = slow
            .removed
            .iter()
            .map(|&(s, e)| MediaCut {
                start_ms: s,
                end_ms: e,
            })
            .collect();
        assert_eq!(
            map.removed_parts(),
            &slow_removed[..],
            "round {round} removed cuts {cuts:?} trim {trim_value:?} file {file_ms:?}"
        );
        assert_eq!(
            map.clip_length_ms(),
            slow.clip_length(),
            "round {round} clip_length cuts {cuts:?} trim {trim_value:?} file {file_ms:?} kept {:?} slow kept {:?} removed {:?}",
            map.kept_parts(),
            slow.kept.len(),
            slow.removed
        );
        assert_eq!(
            map.effective_start_ms(),
            slow.effective_start(),
            "round {round} eff_start cuts {cuts:?} trim {trim_value:?} file {file_ms:?} kept {:?} slow kept {:?} removed {:?}",
            map.kept_parts(),
            slow.kept.first(),
            slow.removed
        );
        assert_eq!(
            map.effective_end_ms(),
            slow.effective_end(),
            "round {round}"
        );
        assert_eq!(map.is_plain(), slow.removed.is_empty(), "round {round}");

        let probe_max = 600u64;
        for ms in 0..=probe_max {
            assert_eq!(
                map.file_to_clip_ms(ms),
                slow.file_to_clip(ms),
                "round {round} file_to_clip({ms}) cuts {cuts:?} trim {trim_value:?} file {file_ms:?}"
            );
            assert_eq!(
                map.file_to_clip_snapped_ms(ms),
                slow.snapped(ms),
                "round {round} snapped({ms}) cuts {cuts:?} trim {trim_value:?} file {file_ms:?}"
            );
            if map.clip_length_ms().is_some() || ms < slow.kept.len() as u64 {
                assert_eq!(
                    map.clip_to_file_ms(ms),
                    slow.clip_to_file(ms),
                    "round {round} clip_to_file({ms}) cuts {cuts:?} trim {trim_value:?} file {file_ms:?}"
                );
            }
            assert_eq!(
                map.removed_at(ms).is_some(),
                slow.in_removed(ms),
                "round {round} removed_at({ms})"
            );
        }

        for x in [
            -1.0,
            -0.0,
            0.0,
            0.5,
            1.5,
            probe_max as f64 - 0.5,
            probe_max as f64,
            probe_max as f64 + 0.5,
            probe_max as f64 + 1.5,
            f64::NAN,
            f64::INFINITY,
        ] {
            assert_eq!(
                map.file_to_clip_f64(x),
                slow.file_to_clip_f64(x),
                "round {round} f64({x}) cuts {cuts:?} trim {trim_value:?} file {file_ms:?}"
            );
        }
        // Every integer boundary as a fraction just before/at/after.
        for ms in 0..=probe_max {
            for frac in [-1.0e-6, 0.0, 1.0e-6] {
                let x = ms as f64 + frac;
                assert_eq!(
                    map.file_to_clip_f64(x),
                    slow.file_to_clip_f64(x),
                    "round {round} f64({x}) cuts {cuts:?} trim {trim_value:?} file {file_ms:?}"
                );
                assert_eq!(
                    map.removed_at_f64(x).is_some(),
                    slow.removed
                        .iter()
                        .any(|&(s, e)| (s as f64) <= x && x < (e as f64)),
                    "round {round} removed_at_f64({x})"
                );
            }
        }
        for ms in 0..=probe_max {
            let expected = slow
                .removed
                .iter()
                .filter(|&&(_, e)| ms < e)
                .min_by_key(|&&(s, _)| s)
                .map(|&(s, e)| MediaCut {
                    start_ms: s,
                    end_ms: e,
                });
            assert_eq!(
                map.next_removed(ms),
                expected,
                "round {round} next_removed({ms}) cuts {cuts:?} trim {trim_value:?} file {file_ms:?}"
            );
        }
    }
}

#[test]
fn huntm109_b_clip_map_hostile_extremes_never_panic() {
    let hostile = [
        cut(0, 0),
        cut(0, 1),
        cut(1, 2),
        cut(u64::MAX, 0),
        cut(u64::MAX, u64::MAX),
        cut(u64::MAX - 1, u64::MAX),
        cut(crate::MAX_TRIM_MS, crate::MAX_TRIM_MS + 1),
        cut(0, u64::MAX),
        cut(5, 1),
    ];
    let trims = [
        None,
        trim(0, None),
        trim(1, Some(1)),
        trim(u64::MAX, Some(0)),
        trim(u64::MAX, Some(u64::MAX)),
        trim(crate::MAX_TRIM_MS, None),
    ];
    let files = [
        None,
        Some(0),
        Some(1),
        Some(u64::MAX),
        Some(crate::MAX_TRIM_MS),
    ];
    for t in trims {
        for f in files {
            let map = ClipMap::new(t, &hostile, f);
            let _ = map.kept_parts();
            let _ = map.removed_parts();
            let _ = map.effective_start_ms();
            let _ = map.effective_end_ms();
            let _ = map.window_start_ms();
            let _ = map.window_end_ms();
            let _ = map.clip_length_ms();
            let _ = map.is_plain();
            for ms in [0, 1, 2, 5, crate::MAX_TRIM_MS, u64::MAX] {
                let _ = map.file_to_clip_ms(ms);
                let _ = map.file_to_clip_snapped_ms(ms);
                let _ = map.clip_to_file_ms(ms);
                let _ = map.removed_at(ms);
                let _ = map.next_removed(ms);
            }
            for x in [f64::NAN, f64::NEG_INFINITY, f64::INFINITY, -1.0, 0.0, 1e30] {
                let _ = map.file_to_clip_f64(x);
                let _ = map.removed_at_f64(x);
            }
        }
    }
}
