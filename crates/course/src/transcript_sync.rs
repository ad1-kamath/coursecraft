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
    let mut expanded = lower;
    for (from, to) in CONTRACTIONS {
        expanded = expanded.replace(from, &format!(" {to} "));
    }
    expanded
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .map(ToOwned::to_owned)
        .collect()
}

struct Tok {
    norm: String,
    word_idx: usize,
}

#[must_use]
pub fn plan_sync(
    targets: &[SyncTarget],
    transcript: &Transcript,
    clip_start_ms: u32,
) -> Vec<SyncProposal> {
    let mut toks: Vec<Tok> = Vec::new();
    for (wi, w) in transcript.words.iter().enumerate() {
        for norm in normalize_tokens(&w.text) {
            toks.push(Tok { norm, word_idx: wi });
        }
    }
    let mut cursor = 0usize;
    let mut out = Vec::with_capacity(targets.len());
    for target in targets {
        let mut ttoks = normalize_tokens(&target.text);
        // Cap hostile/scale input.
        ttoks.truncate(1000);
        if ttoks.is_empty() || toks.is_empty() || cursor >= toks.len() {
            out.push(SyncProposal {
                object_id: target.object_id.clone(),
                part: target.part,
                text: target.text.clone(),
                matched_phrase: String::new(),
                start_ms: None,
                score: 0.0,
                flagged: true,
            });
            continue;
        }
        let m = ttoks.len();
        let seg_start = cursor;
        let seg_len = (toks.len() - seg_start).clamp(1, 5000);
        let seg_end = seg_start + seg_len;
        let n = seg_len;
        // DP cost matrix (m+1) x (n+1)
        let cols = n + 1;
        let mut cost = vec![0f32; (m + 1) * cols];
        let idx = |i: usize, j: usize| i * cols + j;
        for j in 1..=n {
            let p = idx(0, j);
            cost[p] = cost[idx(0, j - 1)] + 0.5;
        }
        for i in 1..=m {
            let p = idx(i, 0);
            cost[p] = cost[idx(i - 1, 0)] + 1.0;
        }
        for i in 1..=m {
            for j in 1..=n {
                let equal = ttoks[i - 1] == toks[seg_start + j - 1].norm;
                let diag = cost[idx(i - 1, j - 1)] + if equal { 0.0 } else { 1.0 };
                let skip_t = cost[idx(i, j - 1)] + 0.5;
                let skip_target = cost[idx(i - 1, j)] + 1.0;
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
        // Backtrace pairs (target pos, transcript token pos in toks).
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        let (mut i, mut j) = (m, best_j);
        while i > 0 || j > 0 {
            if i > 0 && j > 0 {
                let equal = ttoks[i - 1] == toks[seg_start + j - 1].norm;
                let diag = cost[idx(i - 1, j - 1)] + if equal { 0.0 } else { 1.0 };
                if (cost[idx(i, j)] - diag).abs() < 1e-4 {
                    pairs.push((i - 1, seg_start + j - 1));
                    i -= 1;
                    j -= 1;
                    continue;
                }
            }
            if j > 0 && (cost[idx(i, j)] - (cost[idx(i, j - 1)] + 0.5)).abs() < 1e-4 {
                j -= 1;
                continue;
            }
            if i > 0 {
                // skip target token
                i -= 1;
                continue;
            }
            break;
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
        let score = (matches as f32 / m as f32).clamp(0.0, 1.0);
        let flagged = score < 0.55;
        let (matched_phrase, start_ms) = if pairs.is_empty() {
            (String::new(), None)
        } else {
            let first_word = pairs.first().map_or(0, |(_, tj)| toks[*tj].word_idx);
            let last_word = pairs.last().map_or(first_word, |(_, tj)| {
                toks.get(*tj).map_or(first_word, |t| t.word_idx)
            });
            let phrase = transcript
                .words
                .iter()
                .enumerate()
                .filter(|(wi, _)| *wi >= first_word && *wi <= last_word)
                .map(|(_, w)| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let start = if score >= 0.35 {
                transcript.words.get(first_word).map(|w| {
                    clip_start_ms.saturating_add(u32::try_from(w.start_ms).unwrap_or(u32::MAX))
                })
            } else {
                None
            };
            (phrase, start)
        };
        if score >= 0.35 && seg_end >= seg_start && best_j > 0 {
            cursor = seg_start + best_j;
        }
        out.push(SyncProposal {
            object_id: target.object_id.clone(),
            part: target.part,
            text: target.text.clone(),
            matched_phrase,
            start_ms,
            score,
            flagged,
        });
    }
    out
}
