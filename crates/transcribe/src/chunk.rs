//! Silence-aware chunking and overlap merging for long recordings.

use coursecraft_course::{MAX_TRANSCRIPT_WORDS, TranscriptWord};

use super::SAMPLE_RATE;

/// One slice of the audio handed to a model, with chunk-relative samples.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioChunk<'a> {
    /// Sample offset of this chunk in the whole recording.
    pub start_sample: usize,
    /// The chunk borrows its samples from the recording.
    pub samples: &'a [f32],
}

impl AudioChunk<'_> {
    #[must_use]
    pub fn start_ms(&self) -> u64 {
        (self.start_sample as u64).saturating_mul(1000) / u64::from(SAMPLE_RATE)
    }

    #[must_use]
    pub fn end_sample(&self) -> usize {
        self.start_sample.saturating_add(self.samples.len())
    }
}

/// Clamps chunk and overlap durations into safe bounds: a zero chunk length
/// means 30 s, chunk length is capped at 30 seconds, and overlap at half the chunk.
#[must_use]
pub(crate) fn clamp_chunk_params(chunk_secs: u32, overlap_secs: u32) -> (u32, u32) {
    let chunk_secs = if chunk_secs == 0 {
        30
    } else {
        chunk_secs.min(30)
    };
    let overlap_secs = overlap_secs.min(chunk_secs / 2);
    (chunk_secs, overlap_secs)
}

/// Splits `samples` into chunks of about `chunk_secs`, advancing by
/// `chunk_secs - overlap_secs` each time. Each interior boundary is moved to
/// the lowest-energy 100 ms window within two seconds of the nominal cut, so
/// a word is unlikely to be split. Hostile values are clamped: a zero chunk
/// length means 30 s, and the overlap is kept below the chunk length.
#[must_use]
pub fn split_chunks(samples: &[f32], chunk_secs: u32, overlap_secs: u32) -> Vec<AudioChunk<'_>> {
    split_chunks_cancellable(samples, chunk_secs, overlap_secs, || false).unwrap_or_default()
}

pub(crate) fn split_chunks_cancellable(
    samples: &[f32],
    chunk_secs: u32,
    overlap_secs: u32,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<AudioChunk<'_>>, crate::TranscribeError> {
    let rate = SAMPLE_RATE as usize;
    let (chunk_secs, overlap_secs) = clamp_chunk_params(chunk_secs, overlap_secs);
    let chunk_len = chunk_secs as usize * rate;
    let overlap_len = overlap_secs as usize * rate;
    if samples.is_empty() || chunk_len == 0 {
        return Ok(Vec::new());
    }
    if samples.len() <= chunk_len {
        return Ok(vec![AudioChunk {
            start_sample: 0,
            samples,
        }]);
    }
    let search_radius = (2 * rate).min(chunk_len / 4).max(rate / 10);
    let mut chunks = Vec::new();
    let mut start = 0usize;
    loop {
        if cancelled() {
            return Err(crate::TranscribeError::Cancelled);
        }
        let nominal_end = start.saturating_add(chunk_len).min(samples.len());
        let cut = if nominal_end >= samples.len() {
            samples.len()
        } else {
            quietest_cut(samples, nominal_end, search_radius, start).min(nominal_end)
        };
        let cut = cut.max(start + 1).min(samples.len());
        chunks.push(AudioChunk {
            start_sample: start,
            samples: &samples[start..cut],
        });
        if cut >= samples.len() {
            break;
        }
        let next = cut.saturating_sub(overlap_len);
        // Always make progress, even with a pathological overlap.
        start = if next > start { next } else { cut };
        if start >= samples.len() {
            break;
        }
    }
    Ok(chunks)
}

/// The centre of the quietest 100 ms window near `nominal`, searching
/// `search_radius` samples to either side. Ties go to the window closest to
/// the nominal boundary.
fn quietest_cut(samples: &[f32], nominal: usize, search_radius: usize, floor: usize) -> usize {
    let window = (SAMPLE_RATE as usize / 10).max(1);
    let lo = nominal.saturating_sub(search_radius).max(floor + window);
    let hi = nominal
        .saturating_add(search_radius)
        .min(samples.len().saturating_sub(window).max(lo));
    let step = (SAMPLE_RATE as usize / 100).max(1);
    let mut best: Option<(f64, usize, usize)> = None; // (energy, distance, cut)
    let mut w = lo;
    while w <= hi {
        let end = (w + window).min(samples.len());
        let energy: f64 = samples[w..end]
            .iter()
            .map(|&s| {
                let v = if s.is_finite() { f64::from(s) } else { 0.0 };
                v * v
            })
            .sum::<f64>()
            / (end - w).max(1) as f64;
        let centre = w + window / 2;
        let distance = centre.abs_diff(nominal);
        let better = match best {
            None => true,
            Some((best_energy, best_distance, _)) => {
                energy < best_energy - 1e-12
                    || ((energy - best_energy).abs() <= 1e-12 && distance < best_distance)
            }
        };
        if better {
            best = Some((energy, distance, centre));
        }
        w += step;
    }
    best.map_or(nominal, |(_, _, cut)| cut)
        .clamp(floor + 1, samples.len())
}

/// One word normalised for duplicate comparison: lower case, with
/// punctuation removed ("9." and "9" compare equal, "To" and "to" compare
/// equal) but apostrophes kept ("let's"). This matches the word
/// normalisation the speech bench uses for word error rate.
fn normalized(text: &str) -> String {
    let cleaned: String = text
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '\'' || *c == '\u{2019}')
        .map(|c| if c == '\u{2019}' { '\'' } else { c })
        .collect();
    cleaned.trim_matches('\'').to_owned()
}

/// How far apart two timings for the same spoken word may be and still count
/// as one occurrence at a chunk boundary. Two chunks align the same word
/// independently, so their timings can merely abut instead of overlapping
/// (the hunt found a 10 ms gap on sample B). Each alignment can be out by
/// a few 20 ms frames and rough word times are coarser still, so 120 ms
/// covers that shift with margin. It only ever applies inside the overlap
/// zone and each kept word can be matched once (see `merge_one_chunk`), so
/// a genuinely repeated word ("very very") away from a boundary, or
/// repeated a second time at one, is still kept.
const DUPLICATE_GAP_MS: u64 = 120;

/// The gap between two time spans: 0 when they overlap or touch, otherwise
/// the milliseconds between the nearer edges.
fn interval_gap_ms(a_start: u64, a_end: u64, b_start: u64, b_end: u64) -> u64 {
    if a_start < b_end && b_start < a_end {
        0
    } else if a_end <= b_start {
        b_start - a_end
    } else {
        a_start - b_end
    }
}

/// Keeps `words` in the order they are given while making their times never
/// go backwards: a word whose start is earlier than its predecessor's is
/// moved to its predecessor's start, and no word ends before it starts.
pub(crate) fn clamp_monotonic_times(words: &mut [TranscriptWord]) {
    let mut previous_start = 0u64;
    for word in words.iter_mut() {
        if word.start_ms < previous_start {
            word.start_ms = previous_start;
        }
        if word.end_ms < word.start_ms {
            word.end_ms = word.start_ms;
        }
        previous_start = word.start_ms;
    }
}

/// Merges per-chunk words (chunk-relative times, with each chunk's absolute
/// start in milliseconds) into one list in transcript order. A word in a
/// later chunk's overlap zone that repeats a kept word (compared without
/// punctuation or case) whose time span overlaps or touches it within
/// [`DUPLICATE_GAP_MS`] is dropped, and each kept word can match only once.
/// Blank words are skipped and the total is capped. The result is never
/// re-sorted by time, so word order is the transcript order; times that
/// would go backwards are clamped instead.
#[must_use]
pub fn merge_chunk_words(
    chunks_words: &[(u64, Vec<TranscriptWord>)],
    overlap_ms: u64,
) -> Vec<TranscriptWord> {
    let mut out: Vec<TranscriptWord> = Vec::new();
    for (offset_ms, words) in chunks_words {
        merge_one_chunk(&mut out, *offset_ms, words, overlap_ms);
        if out.len() >= MAX_TRANSCRIPT_WORDS {
            break;
        }
    }
    clamp_monotonic_times(&mut out);
    out
}

pub(crate) fn merge_one_chunk(
    out: &mut Vec<TranscriptWord>,
    offset_ms: u64,
    words: &[TranscriptWord],
    overlap_ms: u64,
) {
    let prev_len = out.len();
    // Kept words from earlier chunks that a word in this chunk has already
    // matched as its duplicate. One kept word can only be the duplicate of
    // one incoming word, so a genuinely repeated word ("very very") keeps
    // its second copy even when it abuts the first.
    let mut consumed = vec![false; prev_len];
    for word in words {
        if out.len() >= MAX_TRANSCRIPT_WORDS {
            break;
        }
        if word.text.trim().is_empty() {
            continue;
        }
        let start_ms = offset_ms.saturating_add(word.start_ms);
        let end_ms = offset_ms.saturating_add(word.end_ms).max(start_ms);
        let text_norm = normalized(&word.text);
        let in_overlap = start_ms < offset_ms.saturating_add(overlap_ms.max(1));
        let mut duplicate_of: Option<usize> = None;
        if in_overlap && !text_norm.is_empty() {
            let window_start = prev_len.saturating_sub(64);
            let mut best_gap = u64::MAX;
            for kept_index in window_start..prev_len {
                if consumed.get(kept_index).copied().unwrap_or(false) {
                    continue;
                }
                let Some(kept) = out.get(kept_index) else {
                    continue;
                };
                if normalized(&kept.text) != text_norm {
                    continue;
                }
                let gap = interval_gap_ms(start_ms, end_ms, kept.start_ms, kept.end_ms);
                // On ties the latest kept word wins: it sits nearest the
                // boundary this chunk starts at.
                if gap <= DUPLICATE_GAP_MS && (duplicate_of.is_none() || gap <= best_gap) {
                    duplicate_of = Some(kept_index);
                    best_gap = gap;
                }
            }
        }
        if let Some(kept_index) = duplicate_of {
            if let Some(flag) = consumed.get_mut(kept_index) {
                *flag = true;
            }
            continue;
        }
        out.push(TranscriptWord {
            text: word.text.clone(),
            start_ms,
            end_ms,
            confidence: word
                .confidence
                .filter(|c| c.is_finite())
                .map(|c| c.clamp(0.0, 1.0)),
        });
    }
}
