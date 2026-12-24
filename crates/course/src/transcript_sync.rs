//! Fuzzy script-to-transcript matcher for Sync to narration.

use crate::transcript::Transcript;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SyncTarget {
    pub object_id: String,
    pub part: Option<usize>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SyncProposal {
    pub object_id: String,
    pub part: Option<usize>,
    pub text: String,
    pub matched_phrase: String,
    pub start_ms: Option<u32>,
    pub score: f32,
    pub flagged: bool,
}

const CONTRACTIONS: &[(&str, &str)] = &[
    ("don't", "do not"),
    ("doesn't", "does not"),
    ("didn't", "did not"),
    ("isn't", "is not"),
    ("aren't", "are not"),
    ("wasn't", "was not"),
    ("weren't", "were not"),
    ("won't", "will not"),
    ("can't", "can not"),
    ("cannot", "can not"),
    ("couldn't", "could not"),
    ("shouldn't", "should not"),
    ("wouldn't", "would not"),
    ("haven't", "have not"),
    ("hasn't", "has not"),
    ("it's", "it is"),
    ("that's", "that is"),
    ("what's", "what is"),
    ("here's", "here is"),
    ("there's", "there is"),
    ("he's", "he is"),
    ("she's", "she is"),
    ("i'm", "i am"),
    ("we're", "we are"),
    ("they're", "they are"),
    ("you're", "you are"),
    ("i've", "i have"),
    ("we've", "we have"),
    ("they've", "they have"),
    ("i'll", "i will"),
    ("you'll", "you will"),
    ("he'll", "he will"),
    ("she'll", "she will"),
    ("we'll", "we will"),
    ("they'll", "they will"),
    ("let's", "let us"),
];

#[must_use]
pub fn normalize_tokens(text: &str) -> Vec<String> {
    let lower = text.to_lowercase().replace(['\u{2019}', '\u{02bc}'], "'");
    let cleaned: String = lower
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '\'' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let mut out = Vec::new();
    for raw in cleaned.split_whitespace() {
        let word = raw.trim_matches('\'');
        if word.is_empty() {
            continue;
        }
        if let Some((_, expanded)) = CONTRACTIONS.iter().find(|(from, _)| *from == word) {
            out.extend(expanded.split_whitespace().map(ToOwned::to_owned));
        } else {
            let stripped = word.replace('\'', "");
            if !stripped.is_empty() {
                out.push(stripped);
            }
        }
    }
    out
}

/// Split `transcript` (file time) into one transcript per kept part of
/// `map`, with word times shifted into clip time. A word belongs to the
/// kept part holding its start: a word starting in a removed part or
/// outside the trim window is left out entirely, and a word running
/// past its part's end is shortened to that end. Segment times are clip
/// times, so a word right after a removed part starts at the join.
#[must_use]
pub fn clip_transcript_segments(transcript: &Transcript, map: &crate::ClipMap) -> Vec<Transcript> {
    let mut segments = Vec::with_capacity(map.kept_parts().len());
    for part in map.kept_parts() {
        let mut words = Vec::new();
        for w in &transcript.words {
            if w.start_ms < part.start_ms {
                continue;
            }
            if part.end_ms.is_some_and(|end| w.start_ms >= end) {
                continue;
            }
            let Some(start_clip) = map.file_to_clip_ms(w.start_ms) else {
                continue;
            };
            let end_file = part.end_ms.map_or(w.end_ms, |end| w.end_ms.min(end));
            let end_clip = map
                .file_to_clip_ms(end_file)
                .or_else(|| map.file_to_clip_snapped_ms(end_file))
                .unwrap_or(start_clip)
                .max(start_clip);
            words.push(crate::TranscriptWord {
                text: w.text.clone(),
                start_ms: start_clip,
                end_ms: end_clip,
                confidence: w.confidence,
            });
        }
        let part_start_clip = map.file_to_clip_ms(part.start_ms).unwrap_or(0);
        let part_end_clip = part
            .end_ms
            .and_then(|end| {
                map.file_to_clip_ms(end)
                    .or_else(|| map.file_to_clip_snapped_ms(end))
            })
            .or_else(|| map.clip_length_ms())
            .unwrap_or(part_start_clip);
        segments.push(Transcript {
            schema_version: transcript.schema_version,
            model: transcript.model.clone(),
            aligner: transcript.aligner.clone(),
            language: transcript.language.clone(),
            duration_ms: part_end_clip.saturating_sub(part_start_clip),
            words,
        });
    }
    segments
}

struct Tok {
    norm: String,
    seg: usize,
    word_idx: usize,
}

fn segment_tokens(transcript: &Transcript, seg: usize, toks: &mut Vec<Tok>) {
    for (wi, w) in transcript.words.iter().enumerate() {
        for norm in normalize_tokens(&w.text) {
            toks.push(Tok {
                norm,
                seg,
                word_idx: wi,
            });
        }
    }
}

/// The alignment of one target against one window of transcript tokens.
/// `pairs` are `(target token, window token)` with window-local indices.
struct AlignOut {
    pairs: Vec<(usize, usize)>,
    score: f32,
    best_j: usize,
}

fn align_window(ttoks: &[String], toks: &[Tok]) -> AlignOut {
    let m = ttoks.len();
    let n = toks.len();
    // DP cost matrix (m+1) x (n+1).
    // Semi-global alignment: leading transcript skips (row 0) are free so a
    // target can match after arbitrary spoken intro or filler words, while
    // internal transcript skips cost 0.5 to keep matches locally cohesive.
    // Substitution cost (1.05) exceeds skip_target (1.0) so unmatched
    // boundary words are not pulled into the matched span, while remaining
    // below skip_t + skip_target (1.5) so internal substitutions win.
    const SUB_COST: f32 = 1.05;
    const SKIP_T_COST: f32 = 0.5;
    const SKIP_TARGET_COST: f32 = 1.0;

    let cols = n + 1;
    let mut cost = vec![0f32; (m + 1) * cols];
    let idx = |i: usize, j: usize| i * cols + j;
    for i in 1..=m {
        let p = idx(i, 0);
        cost[p] = cost[idx(i - 1, 0)] + SKIP_TARGET_COST;
    }
    for i in 1..=m {
        for j in 1..=n {
            let equal = ttoks[i - 1] == toks[j - 1].norm;
            let diag = cost[idx(i - 1, j - 1)] + if equal { 0.0 } else { SUB_COST };
            let skip_t = cost[idx(i, j - 1)] + SKIP_T_COST;
            let skip_target = cost[idx(i - 1, j)] + SKIP_TARGET_COST;
            let p = idx(i, j);
            cost[p] = diag.min(skip_t).min(skip_target);
        }
    }
    // Best end j.
    let mut best_j = 0usize;
    let mut best_cost = f32::INFINITY;
    for j in 0..=n {
        let c = cost[idx(m, j)];
        if c < best_cost - 1e-6 {
            best_cost = c;
            best_j = j;
        }
    }
    // Backtrace pairs (target pos, transcript token pos in window) until i == 0.
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let (mut i, mut j) = (m, best_j);
    while i > 0 {
        if j > 0 {
            let equal = ttoks[i - 1] == toks[j - 1].norm;
            let diag = cost[idx(i - 1, j - 1)] + if equal { 0.0 } else { SUB_COST };
            if (cost[idx(i, j)] - diag).abs() < 1e-4 {
                pairs.push((i - 1, j - 1));
                i -= 1;
                j -= 1;
                continue;
            }
        }
        if (cost[idx(i, j)] - (cost[idx(i - 1, j)] + SKIP_TARGET_COST)).abs() < 1e-4 {
            i -= 1;
            continue;
        }
        if j > 0 && (cost[idx(i, j)] - (cost[idx(i, j - 1)] + SKIP_T_COST)).abs() < 1e-4 {
            j -= 1;
            continue;
        }
        i -= 1;
    }
    pairs.reverse();
    let matches = pairs
        .iter()
        .filter(|(ti, tj)| {
            ttoks
                .get(*ti)
                .is_some_and(|a| toks.get(*tj).is_some_and(|t| &t.norm == a))
        })
        .count();
    let score = if m == 0 {
        0.0
    } else {
        (matches as f32 / m as f32).clamp(0.0, 1.0)
    };
    AlignOut {
        pairs,
        score,
        best_j,
    }
}

fn empty_proposal(target: &SyncTarget) -> SyncProposal {
    SyncProposal {
        object_id: target.object_id.clone(),
        part: target.part,
        text: target.text.clone(),
        matched_phrase: String::new(),
        start_ms: None,
        score: 0.0,
        flagged: true,
    }
}

/// Build the proposal for one alignment. `pairs` uses global token
/// indices into `toks`; all paired tokens come from one segment.
fn proposal_from_align(
    target: &SyncTarget,
    segment_refs: &[&Transcript],
    toks: &[Tok],
    pairs: &[(usize, usize)],
    score: f32,
    clip_start_ms: u32,
) -> SyncProposal {
    let flagged = score < 0.55
        || pairs.iter().any(|(_, tj)| {
            toks.get(*tj).is_some_and(|t| {
                segment_refs
                    .get(t.seg)
                    .and_then(|seg| seg.words.get(t.word_idx))
                    .is_some_and(|w| w.confidence == Some(0.0))
            })
        });
    let (matched_phrase, start_ms) = if pairs.is_empty() || score < 0.35 {
        (String::new(), None)
    } else {
        let first = pairs.first().and_then(|(_, tj)| toks.get(*tj));
        let last = pairs.last().and_then(|(_, tj)| toks.get(*tj));
        let (phrase, start) = match (first, last) {
            (Some(first), Some(last)) => {
                let seg = segment_refs.get(first.seg);
                let phrase = seg.map_or_else(String::new, |seg| {
                    seg.words
                        .iter()
                        .enumerate()
                        .filter(|(wi, _)| *wi >= first.word_idx && *wi <= last.word_idx)
                        .map(|(_, w)| w.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                });
                let start = seg.and_then(|seg| seg.words.get(first.word_idx)).map(|w| {
                    clip_start_ms.saturating_add(u32::try_from(w.start_ms).unwrap_or(u32::MAX))
                });
                (phrase, start)
            }
            _ => (String::new(), None),
        };
        (phrase, start)
    };
    SyncProposal {
        object_id: target.object_id.clone(),
        part: target.part,
        text: target.text.clone(),
        matched_phrase,
        start_ms,
        score,
        flagged,
    }
}

#[must_use]
pub fn plan_sync(
    targets: &[SyncTarget],
    transcript: &Transcript,
    clip_start_ms: u32,
) -> Vec<SyncProposal> {
    let mut toks: Vec<Tok> = Vec::new();
    segment_tokens(transcript, 0, &mut toks);
    let segment_refs: [&Transcript; 1] = [transcript];
    let mut cursor = 0usize;
    let mut out = Vec::with_capacity(targets.len());
    for target in targets {
        let mut ttoks = normalize_tokens(&target.text);
        // Cap hostile/scale input.
        ttoks.truncate(1000);
        if ttoks.is_empty() || toks.is_empty() || cursor >= toks.len() {
            out.push(empty_proposal(target));
            continue;
        }
        let window_end = (cursor + 5000).min(toks.len());
        let aligned = align_window(&ttoks, &toks[cursor..window_end]);
        let pairs: Vec<(usize, usize)> = aligned
            .pairs
            .iter()
            .map(|(ti, tj)| (*ti, tj + cursor))
            .collect();
        let proposal = proposal_from_align(
            target,
            &segment_refs,
            &toks,
            &pairs,
            aligned.score,
            clip_start_ms,
        );
        if aligned.score >= 0.35 && aligned.best_j > 0 {
            cursor += aligned.best_j;
        }
        out.push(proposal);
    }
    out
}

/// Like [`plan_sync`], but the transcript is split into segments (the
/// kept parts of a cut clip, in clip time) and one target is matched
/// inside a single segment only: a phrase is never matched across a
/// join as if the removed words between the parts were there. Targets
/// are planned in order; a target that matches well enough in the
/// current segment stays there, otherwise the best later segment wins.
#[must_use]
pub fn plan_sync_segmented(
    targets: &[SyncTarget],
    segments: &[Transcript],
    clip_start_ms: u32,
) -> Vec<SyncProposal> {
    if segments.len() <= 1 {
        return match segments.first() {
            Some(segment) => plan_sync(targets, segment, clip_start_ms),
            None => targets.iter().map(empty_proposal).collect(),
        };
    }
    let segment_refs: Vec<&Transcript> = segments.iter().collect();
    let mut toks: Vec<Tok> = Vec::new();
    let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(segments.len());
    for (seg, segment) in segments.iter().enumerate() {
        let start = toks.len();
        segment_tokens(segment, seg, &mut toks);
        ranges.push((start, toks.len()));
    }
    let mut cursor = 0usize;
    let mut out = Vec::with_capacity(targets.len());
    for target in targets {
        let mut ttoks = normalize_tokens(&target.text);
        ttoks.truncate(1000);
        if ttoks.is_empty() || toks.is_empty() || cursor >= toks.len() {
            out.push(empty_proposal(target));
            continue;
        }
        let mut chosen: Option<(usize, AlignOut)> = None;
        let mut best: Option<(usize, AlignOut)> = None;
        for &(seg_start, seg_end) in &ranges {
            if seg_end <= cursor {
                continue;
            }
            let start = cursor.max(seg_start);
            if start >= seg_end {
                continue;
            }
            let window_end = (start + 5000).min(seg_end);
            let aligned = align_window(&ttoks, &toks[start..window_end]);
            if aligned.score >= 0.55 {
                chosen = Some((start, aligned));
                break;
            }
            if best
                .as_ref()
                .is_none_or(|(_, current)| aligned.score > current.score)
            {
                best = Some((start, aligned));
            }
        }
        let Some((window_start, aligned)) = chosen.or(best) else {
            out.push(empty_proposal(target));
            continue;
        };
        let pairs: Vec<(usize, usize)> = aligned
            .pairs
            .iter()
            .map(|(ti, tj)| (*ti, tj + window_start))
            .collect();
        let proposal = proposal_from_align(
            target,
            &segment_refs,
            &toks,
            &pairs,
            aligned.score,
            clip_start_ms,
        );
        if aligned.score >= 0.35 && aligned.best_j > 0 {
            cursor = window_start + aligned.best_j;
        }
        out.push(proposal);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ClipMap, MediaCut};

    fn word(text: &str, start_ms: u64, end_ms: u64) -> crate::TranscriptWord {
        crate::TranscriptWord {
            text: text.to_owned(),
            start_ms,
            end_ms,
            confidence: None,
        }
    }

    fn transcript(words: Vec<crate::TranscriptWord>) -> Transcript {
        Transcript {
            schema_version: 1,
            model: String::new(),
            aligner: None,
            language: String::new(),
            duration_ms: 20_000,
            words,
        }
    }

    fn target(text: &str) -> SyncTarget {
        SyncTarget {
            object_id: "t1".to_owned(),
            part: None,
            text: text.to_owned(),
        }
    }

    #[test]
    fn m109_s9_segments_drop_removed_words_and_shift_after_a_join() {
        let source = transcript(vec![
            word("before", 0, 1000),
            word("gone", 3000, 4000),
            word("after", 6000, 7000),
            word("tail", 7000, 8000),
        ]);
        let map = ClipMap::new(
            None,
            &[MediaCut {
                start_ms: 2000,
                end_ms: 6000,
            }],
            Some(20_000),
        );
        let segments = clip_transcript_segments(&source, &map);
        assert_eq!(segments.len(), 2);
        let texts: Vec<Vec<&str>> = segments
            .iter()
            .map(|s| s.words.iter().map(|w| w.text.as_str()).collect())
            .collect();
        assert_eq!(texts, vec![vec!["before"], vec!["after", "tail"]]);
        // The first word after the join sits at clip time 2000: file
        // 6000 minus the 4000 ms removed part, which takes no time.
        assert_eq!(segments[1].words[0].start_ms, 2000);
        assert_eq!(segments[1].words[1].start_ms, 3000);
    }

    #[test]
    fn m109_s9_phrase_is_not_matched_across_a_join() {
        // "before after" as one target would match perfectly if the two
        // kept parts were read as one stream; segmented planning must
        // not match it across the join.
        let segments = vec![
            transcript(vec![word("before", 0, 1000)]),
            transcript(vec![word("after", 1000, 2000)]),
        ];
        let proposals = plan_sync_segmented(&[target("before after")], &segments, 5000);
        assert_eq!(proposals.len(), 1);
        assert!(
            proposals[0].score < 0.55 || proposals[0].start_ms.is_none(),
            "{proposals:?}"
        );
        // Each side on its own still matches, at clip-time starts.
        let proposals = plan_sync_segmented(&[target("before"), target("after")], &segments, 5000);
        assert_eq!(proposals[0].start_ms, Some(5000), "{proposals:?}");
        assert_eq!(proposals[1].start_ms, Some(6000), "{proposals:?}");
        assert!(!proposals[1].flagged, "{proposals:?}");
    }

    #[test]
    fn m109_s9_segmented_without_cuts_matches_plan_sync() {
        let source = transcript(vec![word("hello", 100, 200), word("world", 300, 400)]);
        let map = ClipMap::new(None, &[], Some(20_000));
        let segments = clip_transcript_segments(&source, &map);
        let plain = plan_sync(&[target("hello world")], &source, 1000);
        let segmented = plan_sync_segmented(&[target("hello world")], &segments, 1000);
        assert_eq!(segmented, plain);
    }
}
