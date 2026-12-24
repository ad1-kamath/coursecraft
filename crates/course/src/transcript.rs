//! Word-timed transcript sidecars (pure data, hostile-input safe).
//!
//! A transcript lives beside its media file as `<media_src>.transcript.json`
//! and is never part of `course.json`. See `docs/spec/course-model.md`.

use serde::{Deserialize, Serialize};
use std::fmt;

pub const TRANSCRIPT_SCHEMA_VERSION: u32 = 1;
pub const TRANSCRIPT_SIDECAR_SUFFIX: &str = ".transcript.json";
pub const MAX_TRANSCRIPT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_TRANSCRIPT_WORDS: usize = 100_000;
pub const MAX_WORD_CHARS: usize = 128;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TranscriptWord {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transcript {
    pub schema_version: u32,
    #[serde(default)]
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aligner: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub language: String,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub words: Vec<TranscriptWord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentenceSpan {
    pub start_word: usize,
    pub end_word: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    pub preview_words: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranscriptError {
    TooLarge,
    InvalidJson(String),
    UnsupportedVersion(u32),
}

impl fmt::Display for TranscriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => write!(f, "transcript exceeds {MAX_TRANSCRIPT_BYTES} bytes"),
            Self::InvalidJson(m) => write!(f, "invalid transcript JSON: {m}"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported transcript version {v}"),
        }
    }
}

impl std::error::Error for TranscriptError {}

#[must_use]
pub fn transcript_sidecar_src(media_src: &str) -> Option<String> {
    if media_src.trim().is_empty()
        || media_src.contains("..")
        || !crate::is_safe_media_path(media_src)
    {
        return None;
    }
    Some(format!("{media_src}{TRANSCRIPT_SIDECAR_SUFFIX}"))
}

fn truncate_chars(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

pub fn parse_transcript(bytes: &[u8]) -> Result<Transcript, TranscriptError> {
    if bytes.len() > MAX_TRANSCRIPT_BYTES {
        return Err(TranscriptError::TooLarge);
    }
    let mut t: Transcript =
        serde_json::from_slice(bytes).map_err(|e| TranscriptError::InvalidJson(e.to_string()))?;
    if t.schema_version != TRANSCRIPT_SCHEMA_VERSION {
        return Err(TranscriptError::UnsupportedVersion(t.schema_version));
    }
    t.words.truncate(MAX_TRANSCRIPT_WORDS);
    let mut words: Vec<TranscriptWord> = Vec::with_capacity(t.words.len());
    for mut w in t.words {
        let text = truncate_chars(w.text.trim(), MAX_WORD_CHARS);
        if text.is_empty() {
            continue;
        }
        w.text = text;
        if w.end_ms < w.start_ms {
            w.end_ms = w.start_ms;
        }
        w.confidence = w
            .confidence
            .filter(|c| c.is_finite())
            .map(|c| c.clamp(0.0, 1.0));
        words.push(w);
    }
    words.sort_by_key(|w| w.start_ms);
    t.words = words;
    Ok(t)
}

pub fn to_transcript_json(t: &Transcript) -> Result<Vec<u8>, TranscriptError> {
    if t.schema_version != TRANSCRIPT_SCHEMA_VERSION {
        return Err(TranscriptError::UnsupportedVersion(t.schema_version));
    }
    if t.words.len() > MAX_TRANSCRIPT_WORDS {
        return Err(TranscriptError::TooLarge);
    }
    // Reserve one byte for the trailing newline, and stop serialization itself
    // at the reader's cap even when a caller supplies a huge string.
    struct BoundedJson(Vec<u8>);
    impl std::io::Write for BoundedJson {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() >= MAX_TRANSCRIPT_BYTES.saturating_sub(self.0.len()) {
                return Err(std::io::Error::other("transcript size limit"));
            }
            self.0.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut output = BoundedJson(Vec::new());
    serde_json::to_writer_pretty(&mut output, t).map_err(|e| {
        if e.is_io() {
            TranscriptError::TooLarge
        } else {
            TranscriptError::InvalidJson(e.to_string())
        }
    })?;
    output.0.push(b'\n');
    Ok(output.0)
}

/// Retiming a transcript through a destructive edit's time map: words
/// inside a removed part go, a word over one shortens to its kept
/// span, and the rest move to the rendered file's times. The result
/// belongs beside the rendered file, never beside the original.
#[must_use]
pub fn retime_transcript(t: &Transcript, map: &crate::media_edit::EditTimeMap) -> Transcript {
    let mut words: Vec<TranscriptWord> = Vec::with_capacity(t.words.len());
    for word in &t.words {
        let span = if word.end_ms > word.start_ms {
            map.span_to_output_ms(word.start_ms, word.end_ms)
        } else {
            map.file_to_output_ms(word.start_ms)
                .map(|at_ms| (at_ms, at_ms))
        };
        if let Some((start_ms, end_ms)) = span {
            words.push(TranscriptWord {
                start_ms,
                end_ms,
                ..word.clone()
            });
        }
    }
    Transcript {
        duration_ms: map.output_length_ms().unwrap_or(t.duration_ms),
        words,
        ..t.clone()
    }
}

fn is_terminal(text: &str) -> bool {
    let t = text.trim_end_matches(['"', '\'', ')', ']']);
    t.ends_with(['.', '!', '?', '…'])
}

#[must_use]
pub fn sentence_spans(words: &[TranscriptWord]) -> Vec<SentenceSpan> {
    let mut out = Vec::new();
    if words.is_empty() {
        return out;
    }
    let mut start = 0usize;
    for i in 0..words.len() {
        let is_last = i + 1 == words.len();
        let count = i + 1 - start;
        let break_here = is_last
            || is_terminal(&words[i].text)
            || count >= 24
            || words
                .get(i + 1)
                .is_some_and(|n| n.start_ms.saturating_sub(words[i].end_ms) >= 800);
        if break_here {
            let slice = &words[start..=i];
            let text = slice
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let preview_n = slice.len().min(3);
            let mut preview = slice[..preview_n]
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            if slice.len() > preview_n {
                preview.push_str(" …");
            }
            out.push(SentenceSpan {
                start_word: start,
                end_word: i + 1,
                start_ms: slice.first().map_or(0, |w| w.start_ms),
                end_ms: slice.last().map_or(0, |w| w.end_ms),
                text,
                preview_words: preview,
            });
            start = i + 1;
        }
    }
    out
}

#[must_use]
pub fn words_to_webvtt_cues(
    words: &[TranscriptWord],
    max_chars: usize,
    max_duration_ms: u64,
) -> Vec<(u64, u64, String)> {
    let max_chars = if max_chars == 0 { 84 } else { max_chars };
    let max_duration_ms = if max_duration_ms == 0 {
        6000
    } else {
        max_duration_ms
    };
    fn flush_cue(out: &mut Vec<(u64, u64, String)>, cur: &mut Vec<&TranscriptWord>) {
        if cur.is_empty() {
            return;
        }
        let text = cur
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let s = cur.first().map_or(0, |w| w.start_ms).min(u64::MAX - 1);
        let e = cur.iter().map(|w| w.end_ms).max().unwrap_or(s).max(s + 1);
        out.push((s, e, text));
        cur.clear();
    }
    let mut out: Vec<(u64, u64, String)> = Vec::new();
    let mut cur: Vec<&TranscriptWord> = Vec::new();
    let mut cur_chars = 0usize;
    let mut cur_end = 0;
    for word in words {
        if word.text.trim().is_empty() {
            continue;
        }
        let mut flush = false;
        if let Some(first) = cur.first() {
            let gap = word.start_ms.saturating_sub(cur_end);
            let dur = cur_end.max(word.end_ms).saturating_sub(first.start_ms);
            if gap >= 600
                || dur > max_duration_ms
                || cur_chars + 1 + word.text.chars().count() > max_chars
            {
                flush = true;
            }
        }
        if flush {
            flush_cue(&mut out, &mut cur);
            cur_chars = 0;
            cur_end = 0;
        }
        if !cur.is_empty() {
            cur_chars += 1;
        }
        cur_chars += word.text.chars().count();
        cur_end = cur_end.max(word.end_ms);
        cur.push(word);
        if is_terminal(&word.text) {
            flush_cue(&mut out, &mut cur);
            cur_chars = 0;
            cur_end = 0;
        }
    }
    flush_cue(&mut out, &mut cur);
    out
}
