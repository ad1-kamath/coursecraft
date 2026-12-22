//! `bench-speech`: measure the local speech models (load time, run time,
//! real-time factor, peak memory, and word error / word-onset error on the
//! sample narrations). This is the yardstick for milestone 107: every later
//! step must keep transcripts, onsets and Kokoro audio within the tolerances
//! in `docs/testing/m107-bench-baseline.md`.
//!
//! Transcription models are measured on their own (Whisper without the
//! word-timing helper, which is measured separately as `aligner`), so load
//! and run times stay attributable to one model.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

use coursecraft_transcribe::registry::ModelId;

/// Compute device asked for with `--device`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum BenchDevice {
    Cpu,
    Metal,
    #[default]
    Auto,
}

impl BenchDevice {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Metal => "metal",
            Self::Auto => "auto",
        }
    }
}

/// Arguments for `bench-speech`.
#[derive(Debug, Clone)]
pub struct BenchSpeechArgs {
    pub model: String,
    pub models_dir: Option<PathBuf>,
    pub samples: Option<PathBuf>,
    pub device: BenchDevice,
    pub repeats: u32,
    /// Chunk overlap to measure with; zero means each model's registry
    /// overlap (step b2 measured 2, 3 and 5 s this way).
    pub overlap_secs: u32,
    pub json: Option<PathBuf>,
    pub reference: Option<PathBuf>,
    pub wav_out: Option<PathBuf>,
}

/// Every bench model id, in the order `all` runs them.
pub const BENCH_MODELS: &[&str] = &[
    "whisper-tiny-en",
    "whisper-base-en",
    "whisper-small-en",
    "parakeet",
    "cohere-nano",
    "cohere-full",
    "aligner",
    "kokoro",
];

/// The canonical bench ids for `requested` (`all` expands to every model).
/// Registry slugs are accepted as aliases.
///
/// # Errors
/// A plain sentence naming the accepted ids.
pub fn bench_model_ids(requested: &str) -> Result<Vec<String>, String> {
    let known = BENCH_MODELS.join(", ");
    match requested {
        "all" => Ok(BENCH_MODELS.iter().map(|id| (*id).to_owned()).collect()),
        "whisper-tiny-en" | "whisper-base-en" | "whisper-small-en" | "kokoro" => {
            Ok(vec![requested.to_owned()])
        }
        "parakeet" | "parakeet-tdt-0.6b-v2" => Ok(vec!["parakeet".to_owned()]),
        "cohere-nano" | "cohere-transcribe-2-nano" => Ok(vec!["cohere-nano".to_owned()]),
        "cohere-full" | "cohere-transcribe-2" => Ok(vec!["cohere-full".to_owned()]),
        "aligner" | "wav2vec2-base-960h" => Ok(vec!["aligner".to_owned()]),
        other => Err(format!(
            "unknown bench-speech model {other:?}; expected one of: all, {known}"
        )),
    }
}

/// The registry model behind a bench id (none for Kokoro).
#[must_use]
pub fn registry_id(bench_id: &str) -> Option<ModelId> {
    match bench_id {
        "whisper-tiny-en" => Some(ModelId::WhisperTinyEn),
        "whisper-base-en" => Some(ModelId::WhisperBaseEn),
        "whisper-small-en" => Some(ModelId::WhisperSmallEn),
        "parakeet" => Some(ModelId::ParakeetTdt06bV2),
        "cohere-nano" => Some(ModelId::CohereTranscribe2Nano),
        "cohere-full" => Some(ModelId::CohereTranscribe2),
        "aligner" => Some(ModelId::Wav2vec2Base960h),
        _ => None,
    }
}

/// `~/Models/coursecraft`, or a relative fallback when there is no home.
#[must_use]
pub fn default_models_dir() -> PathBuf {
    let home = ["HOME", "USERPROFILE"]
        .iter()
        .find_map(std::env::var_os)
        .filter(|value| !value.is_empty());
    match home {
        Some(home) => PathBuf::from(home).join("Models").join("coursecraft"),
        None => PathBuf::from(".coursecraft-models"),
    }
}

/// Resolves the compute device: `(use the loaders' Metal switch, label)`.
/// `auto` prefers Metal where it starts and otherwise uses the CPU; an
/// explicit `metal` request fails when Metal is unavailable.
///
/// # Errors
/// A plain sentence when Metal was asked for but cannot start.
pub fn resolve_device(requested: BenchDevice) -> Result<(bool, &'static str), String> {
    match requested {
        BenchDevice::Cpu => Ok((false, "cpu")),
        BenchDevice::Metal => {
            if coursecraft_transcribe::device::metal_available() {
                Ok((true, "metal"))
            } else {
                Err("Metal is not available on this machine.".to_owned())
            }
        }
        BenchDevice::Auto => {
            if coursecraft_transcribe::device::metal_available() {
                Ok((true, "metal"))
            } else {
                Ok((false, "cpu"))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Pure helpers: statistics, word error, onset error

/// Median of `values` (non-finite values are dropped).
#[must_use]
pub fn median_f64(values: &[f64]) -> Option<f64> {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted.get(mid).copied()
    } else {
        let lo = sorted.get(mid - 1).copied().unwrap_or(0.0);
        let hi = sorted.get(mid).copied().unwrap_or(0.0);
        Some((lo + hi) / 2.0)
    }
}

/// The 95th percentile: the smallest value `v` with at least 95% of the
/// values at or below it (nearest-rank), or none for empty input.
#[must_use]
pub fn percentile95(values: &[f64]) -> Option<f64> {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(f64::total_cmp);
    let rank = (sorted.len() * 95).div_ceil(100).max(1);
    sorted.get(rank - 1).copied()
}

/// One word, normalised for comparison: lower case, with punctuation
/// removed ("U.K." and "UK" compare equal) but apostrophes kept ("let's").
#[must_use]
pub fn normalize_word(word: &str) -> String {
    let cleaned: String = word
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '\'' || *c == '\u{2019}')
        .map(|c| if c == '\u{2019}' { '\'' } else { c })
        .collect();
    cleaned.trim_matches('\'').to_owned()
}

fn normalized_words(words: &[String]) -> Vec<String> {
    words
        .iter()
        .map(|w| normalize_word(w))
        .filter(|w| !w.is_empty())
        .collect()
}

/// Word-level edit distance between two normalised sequences.
#[must_use]
pub fn word_edit_distance(reference: &[String], hypothesis: &[String]) -> usize {
    let reference = normalized_words(reference);
    let hypothesis = normalized_words(hypothesis);
    if reference.is_empty() {
        return hypothesis.len();
    }
    if hypothesis.is_empty() {
        return reference.len();
    }
    let mut previous: Vec<usize> = (0..=hypothesis.len()).collect();
    let mut current: Vec<usize> = vec![0; hypothesis.len() + 1];
    for (i, ref_word) in reference.iter().enumerate() {
        current[0] = i + 1;
        for (j, hyp_word) in hypothesis.iter().enumerate() {
            let substitution = previous
                .get(j)
                .copied()
                .unwrap_or(usize::MAX)
                .saturating_add(usize::from(ref_word != hyp_word));
            let deletion = previous
                .get(j + 1)
                .copied()
                .unwrap_or(usize::MAX)
                .saturating_add(1);
            let insertion = current
                .get(j)
                .copied()
                .unwrap_or(usize::MAX)
                .saturating_add(1);
            if let Some(slot) = current.get_mut(j + 1) {
                *slot = substitution.min(deletion).min(insertion);
            }
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous.last().copied().unwrap_or(0)
}

/// Word error rate: word edit distance over the number of reference words.
/// An empty reference scores 0 for an empty hypothesis and 1 otherwise.
#[must_use]
pub fn word_error_rate(reference: &[String], hypothesis: &[String]) -> f64 {
    let reference_len = normalized_words(reference).len();
    if reference_len == 0 {
        return if normalized_words(hypothesis).is_empty() {
            0.0
        } else {
            1.0
        };
    }
    word_edit_distance(reference, hypothesis) as f64 / reference_len as f64
}

/// Absolute word-onset errors in milliseconds. The two sequences are aligned
/// word by word (optimal edit alignment over normalised words); every
/// reference word paired with a hypothesis word — matched or substituted —
/// contributes `|hypothesis start − reference start|`. Inserted and deleted
/// words contribute nothing.
pub fn onset_errors(
    reference: &[(String, u64)],
    hypothesis: &[(String, u64)],
) -> Result<Vec<f64>, String> {
    bounded_onsets(reference, hypothesis, 4_000_000)
}

fn bounded_onsets(
    reference: &[(String, u64)],
    hypothesis: &[(String, u64)],
    budget: usize,
) -> Result<Vec<f64>, String> {
    if reference
        .len()
        .checked_add(1)
        .and_then(|rows| rows.checked_mul(hypothesis.len().checked_add(1)?))
        .is_none_or(|cells| cells > budget)
    {
        return Err("Too many words to score onset errors.".to_owned());
    }
    let reference: Vec<(String, u64)> = reference
        .iter()
        .map(|(w, t)| (normalize_word(w), *t))
        .filter(|(w, _)| !w.is_empty())
        .collect();
    let hypothesis: Vec<(String, u64)> = hypothesis
        .iter()
        .map(|(w, t)| (normalize_word(w), *t))
        .filter(|(w, _)| !w.is_empty())
        .collect();
    let (n, m) = (reference.len(), hypothesis.len());
    if n == 0 || m == 0 {
        return Ok(Vec::new());
    }
    // DP table of edit costs.
    let mut cost = vec![vec![0usize; m + 1]; n + 1];
    for j in 0..=m {
        if let Some(first_row) = cost.first_mut()
            && let Some(slot) = first_row.get_mut(j)
        {
            *slot = j;
        }
    }
    for i in 1..=n {
        if let Some(first) = cost.get_mut(i).and_then(|row| row.first_mut()) {
            *first = i;
        }
        for j in 1..=m {
            let substitute = cost
                .get(i - 1)
                .and_then(|row| row.get(j - 1))
                .copied()
                .unwrap_or(0)
                + usize::from(
                    reference.get(i - 1).map_or("", |(w, _)| w.as_str())
                        != hypothesis.get(j - 1).map_or("", |(w, _)| w.as_str()),
                );
            let delete = cost
                .get(i - 1)
                .and_then(|row| row.get(j))
                .copied()
                .unwrap_or(usize::MAX)
                .saturating_add(1);
            let insert = cost
                .get(i)
                .and_then(|row| row.get(j - 1))
                .copied()
                .unwrap_or(usize::MAX)
                .saturating_add(1);
            if let Some(slot) = cost.get_mut(i).and_then(|row| row.get_mut(j)) {
                *slot = substitute.min(delete).min(insert);
            }
        }
    }
    // Backtrack the alignment, preferring pairs, then deletions, then inserts.
    let mut paired: Vec<f64> = Vec::new();
    let (mut i, mut j) = (n, m);
    while i > 0 || j > 0 {
        let here = cost.get(i).and_then(|row| row.get(j)).copied().unwrap_or(0);
        let pair_cost = if i > 0 && j > 0 {
            let words_differ = reference.get(i - 1).map_or("", |(w, _)| w.as_str())
                != hypothesis.get(j - 1).map_or("", |(w, _)| w.as_str());
            Some(
                cost.get(i - 1)
                    .and_then(|row| row.get(j - 1))
                    .copied()
                    .unwrap_or(0)
                    .saturating_add(usize::from(words_differ)),
            )
        } else {
            None
        };
        if pair_cost == Some(here)
            && let (Some((_, ref_start)), Some((_, hyp_start))) =
                (reference.get(i - 1), hypothesis.get(j - 1))
        {
            let error = ref_start.abs_diff(*hyp_start) as f64;
            paired.push(error);
            i -= 1;
            j -= 1;
            continue;
        }
        let delete_cost = if i > 0 {
            Some(
                cost.get(i - 1)
                    .and_then(|row| row.get(j))
                    .copied()
                    .unwrap_or(0)
                    .saturating_add(1),
            )
        } else {
            None
        };
        if delete_cost == Some(here) && i > 0 {
            i -= 1;
            continue;
        }
        if j > 0 {
            j -= 1;
            continue;
        }
        break;
    }
    paired.reverse();
    Ok(paired)
}

/// Root-mean-square level of `samples` (non-finite samples count as silence).
#[must_use]
pub fn rms(samples: &[f32]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples
        .iter()
        .map(|s| {
            let v = if s.is_finite() { f64::from(*s) } else { 0.0 };
            v * v
        })
        .sum();
    (sum / samples.len() as f64).sqrt()
}

/// `(max absolute difference, mean absolute difference)` over the common
/// prefix of two signals, or none when there is no common sample.
#[must_use]
pub fn signal_diff(a: &[f32], b: &[f32]) -> Option<(f64, f64)> {
    let n = a.len().min(b.len());
    if n == 0 {
        return None;
    }
    let (mut max, mut total) = (0.0_f64, 0.0_f64);
    for index in 0..n {
        let x = a.get(index).copied().unwrap_or(0.0);
        let y = b.get(index).copied().unwrap_or(0.0);
        let delta = (f64::from(x) - f64::from(y)).abs();
        if delta.is_finite() {
            max = max.max(delta);
            total += delta;
        }
    }
    Some((max, total / n as f64))
}

// ---------------------------------------------------------------------------
// WAV reading (PCM16 / float32, mono or multi-channel downmixed)

/// The most measured repeats `bench-speech` accepts: enough for a median,
/// and a typo cannot start a practically endless run.
pub const MAX_BENCH_REPEATS: u32 = 100;

/// Decodes a WAV file to mono `f32` samples plus its sample rate.
///
/// # Errors
/// A plain sentence when the file is not a supported WAV.
#[allow(dead_code)]
pub fn parse_wav(bytes: &[u8]) -> Result<(Vec<f32>, u32), String> {
    let (samples, rate, _channels) = parse_wav_detailed(bytes)?;
    Ok((samples, rate))
}

/// [`parse_wav`] plus the file's declared channel count, for callers that
/// must tell a mono file from a downmixed one.
fn parse_wav_detailed(bytes: &[u8]) -> Result<(Vec<f32>, u32, u16), String> {
    let chunk = |offset: usize, len: usize| -> Result<&[u8], String> {
        bytes
            .get(offset..offset.saturating_add(len))
            .ok_or_else(|| "The WAV file is truncated.".to_owned())
    };
    if bytes.len() < 44 || chunk(0, 4)? != b"RIFF" || chunk(8, 4)? != b"WAVE" {
        return Err("The reference is not a WAV file.".to_owned());
    }
    let (mut format, mut channels, mut sample_rate, mut bits) = (0u16, 0u16, 0u32, 0u16);
    let mut data: Option<&[u8]> = None;
    let mut offset = 12usize;
    while offset + 8 <= bytes.len() {
        let id = chunk(offset, 4)?;
        let size = u32::from_le_bytes([
            bytes.get(offset + 4).copied().unwrap_or(0),
            bytes.get(offset + 5).copied().unwrap_or(0),
            bytes.get(offset + 6).copied().unwrap_or(0),
            bytes.get(offset + 7).copied().unwrap_or(0),
        ]) as usize;
        let body_start = offset + 8;
        let body = chunk(body_start, size)?;
        if id == b"fmt " {
            format = u16::from_le_bytes([
                body.first().copied().unwrap_or(0),
                body.get(1).copied().unwrap_or(0),
            ]);
            channels = u16::from_le_bytes([
                body.get(2).copied().unwrap_or(0),
                body.get(3).copied().unwrap_or(0),
            ]);
            sample_rate = u32::from_le_bytes([
                body.get(4).copied().unwrap_or(0),
                body.get(5).copied().unwrap_or(0),
                body.get(6).copied().unwrap_or(0),
                body.get(7).copied().unwrap_or(0),
            ]);
            bits = u16::from_le_bytes([
                body.get(14).copied().unwrap_or(0),
                body.get(15).copied().unwrap_or(0),
            ]);
        } else if id == b"data" {
            data = Some(body);
        }
        offset = body_start.saturating_add(size).saturating_add(size % 2);
    }
    let Some(data) = data else {
        return Err("The WAV file has no audio data.".to_owned());
    };
    let declared_channels = channels;
    let channels = usize::from(channels.max(1));
    let mut samples = Vec::new();
    match (format, bits) {
        (1, 16) => {
            let frame_bytes = channels.saturating_mul(2);
            if frame_bytes == 0 {
                return Err("The WAV file has no audio data.".to_owned());
            }
            for frame in data.chunks_exact(frame_bytes) {
                let mut sum = 0.0_f32;
                for channel in 0..channels {
                    let at = channel.saturating_mul(2);
                    let value = i16::from_le_bytes([
                        frame.get(at).copied().unwrap_or(0),
                        frame.get(at + 1).copied().unwrap_or(0),
                    ]);
                    sum += f32::from(value) / 32_768.0;
                }
                samples.push(sum / channels as f32);
            }
        }
        (3, 32) => {
            let frame_bytes = channels.saturating_mul(4);
            if frame_bytes == 0 {
                return Err("The WAV file has no audio data.".to_owned());
            }
            for frame in data.chunks_exact(frame_bytes) {
                let mut sum = 0.0_f32;
                for channel in 0..channels {
                    let at = channel.saturating_mul(4);
                    let value = f32::from_le_bytes([
                        frame.get(at).copied().unwrap_or(0),
                        frame.get(at + 1).copied().unwrap_or(0),
                        frame.get(at + 2).copied().unwrap_or(0),
                        frame.get(at + 3).copied().unwrap_or(0),
                    ]);
                    sum += if value.is_finite() { value } else { 0.0 };
                }
                samples.push(sum / channels as f32);
            }
        }
        _ => return Err("The reference WAV must be 16-bit PCM or 32-bit float.".to_owned()),
    }
    Ok((samples, sample_rate.max(1), declared_channels))
}

/// The samples of a Kokoro reference WAV, checked against what it is
/// compared with: mono, at Kokoro's own sample rate, and not empty. A file
/// at any other rate would compare raw samples from different moments, so
/// its differences would be meaningless however tidy they look.
///
/// # Errors
/// A plain sentence naming the rate, channel count or emptiness problem.
pub fn kokoro_reference_samples(bytes: &[u8]) -> Result<Vec<f32>, String> {
    let (samples, rate, channels) = parse_wav_detailed(bytes)?;
    if channels != 1 {
        return Err(format!(
            "The reference WAV must be mono (1 channel); this one has {channels} channel(s)."
        ));
    }
    if rate != coursecraft_kokoro::SAMPLE_RATE {
        return Err(format!(
            "The reference WAV must be {} Hz; this one is {rate} Hz.",
            coursecraft_kokoro::SAMPLE_RATE
        ));
    }
    if samples.is_empty() {
        return Err("The reference WAV has no audio samples.".to_owned());
    }
    Ok(samples)
}

// ---------------------------------------------------------------------------
// Memory measurement (no new crates; "not measured" where a platform has
// no safe way to read it)

#[derive(Debug, Default, Clone, Copy)]
struct PeakMemory {
    rss_bytes: Option<u64>,
    footprint_bytes: Option<u64>,
}

impl PeakMemory {
    fn observe_rss(&mut self, bytes: Option<u64>) {
        if let Some(bytes) = bytes {
            self.rss_bytes = Some(self.rss_bytes.map_or(bytes, |peak| peak.max(bytes)));
        }
    }
    fn observe_footprint(&mut self, bytes: Option<u64>) {
        if let Some(bytes) = bytes {
            self.footprint_bytes = Some(self.footprint_bytes.map_or(bytes, |peak| peak.max(bytes)));
        }
    }
}

/// Parses `VmRSS:      1234 kB` out of `/proc/self/status`.
#[must_use]
#[allow(dead_code)]
pub fn parse_vm_rss_kb(status: &str) -> Option<u64> {
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            // A negative or decimal token cannot parse as u64; zero is not a
            // reading either, so both fall through as "not measured".
            return rest
                .split_whitespace()
                .next()
                .and_then(|token| token.parse::<u64>().ok())
                .filter(|kb| *kb > 0);
        }
    }
    None
}

/// Parses the `Footprint: 1234 MB` headline out of macOS `footprint` output.
#[must_use]
#[allow(dead_code)]
pub fn parse_footprint_bytes(text: &str) -> Option<u64> {
    for line in text.lines() {
        let Some(at) = line.find("Footprint:") else {
            continue;
        };
        let rest = &line[at + "Footprint:".len()..];
        let mut fields = rest.split_whitespace();
        let token = fields.next()?;
        let cleaned: String = token.chars().filter(|c| *c != ',').collect();
        let number: f64 = cleaned.parse().ok()?;
        let unit = fields.next().unwrap_or("B");
        let multiplier = match unit {
            "KB" => 1024.0,
            "MB" => 1024.0 * 1024.0,
            "GB" => 1024.0 * 1024.0 * 1024.0,
            _ => 1.0,
        };
        let bytes = number * multiplier;
        if bytes.is_finite() && bytes > 0.0 {
            let whole = bytes as u64;
            return if whole > 0 { Some(whole) } else { None };
        }
        return None;
    }
    None
}

/// Parses tasklist CSV memory (`"1,234 K"`) from Windows, in KiB.
///
/// `tasklist` always prints a whole KiB count, but the thousands
/// separator is locale text: `,` in the US, `.` in much of Europe and a
/// (non-breaking) space in France and elsewhere. The unit word that
/// follows (`K`, `Ko`, ...) is stripped, signs are rejected, and a
/// separator followed by a group that is not three digits is a decimal
/// point (`12.5 K` is 12 KiB) rather than a thousands separator. A
/// negative, zero or malformed figure is rejected: keeping only its
/// digits would read `-1 K` as 1 KiB.
#[must_use]
#[allow(dead_code)]
pub fn parse_tasklist_kb(csv: &str) -> Option<u64> {
    for line in csv.lines() {
        // Each field is quoted, and the memory figure itself contains a
        // comma ("1,234 K"), so read the quoted fields, not comma fields.
        let quoted: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
        if let Some(field) = quoted.last()
            && let Some(kb) = parse_tasklist_field(field)
        {
            return Some(kb);
        }
    }
    None
}

/// One tasklist memory field (`1,234 K`, `123.456 K`, `123 Ko` with a
/// non-breaking space) as whole KiB, or none when it is signed,
/// malformed or zero.
fn parse_tasklist_field(field: &str) -> Option<u64> {
    if field.contains(['-', '+']) {
        return None;
    }
    // The number runs up to the unit word: digits plus thousands
    // separators (comma, dot, space, non-breaking or narrow space).
    let is_separator = |c: char| matches!(c, ',' | '.' | ' ' | '\u{00a0}' | '\u{202f}');
    let numeric_end = field
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_digit() || is_separator(*c)))
        .map(|(index, _)| index)
        .unwrap_or(field.len());
    let numeric = field[..numeric_end].trim_matches(is_separator);
    let unit = field[numeric_end..].trim();
    if numeric.is_empty()
        || numeric.starts_with(is_separator)
        || numeric.ends_with(is_separator)
        || !unit.chars().all(|c| c.is_alphabetic())
    {
        return None;
    }
    // Split into digit groups at every separator.
    let mut groups: Vec<&str> = Vec::new();
    let mut group_start = 0_usize;
    for (index, c) in numeric.char_indices() {
        if is_separator(c) {
            groups.push(&numeric[group_start..index]);
            group_start = index + c.len_utf8();
        }
    }
    groups.push(&numeric[group_start..]);
    if groups.iter().any(|group| group.is_empty()) {
        return None;
    }
    // A lone `.`/`,` separator whose trailing group is not three digits
    // is a decimal point: the reading is the whole KiB it holds.
    let separator_kinds: Vec<char> = numeric.chars().filter(|c| is_separator(*c)).collect();
    if separator_kinds.len() == 1 && matches!(separator_kinds[0], '.' | ',') && groups[1].len() != 3
    {
        let kb: u64 = groups[0].parse().ok()?;
        return if kb == 0 { None } else { Some(kb) };
    }
    // Otherwise every separator is a thousands separator, so every
    // group after the first must hold exactly three digits.
    if groups[1..].iter().any(|group| group.len() != 3) {
        return None;
    }
    let digits: String = groups.concat();
    let kb: u64 = digits.parse().ok()?;
    if kb == 0 { None } else { Some(kb) }
}

fn current_rss_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(status) = std::fs::read_to_string("/proc/self/status")
            && let Some(kb) = parse_vm_rss_kb(&status)
        {
            return Some(kb.saturating_mul(1024));
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Stdio;
        // No console window: this runs every 50 ms from a possibly
        // windowless (`#![windows_subsystem = "windows"]`) process.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let pid = std::process::id().to_string();
        let filter = format!("PID eq {pid}");
        let output = std::process::Command::new("tasklist")
            .args(["/FI", &filter, "/FO", "CSV", "/NH"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        if output.status.success()
            && let Some(kb) = parse_tasklist_kb(&String::from_utf8_lossy(&output.stdout))
        {
            return Some(kb.saturating_mul(1024));
        }
        None
    }
    #[cfg(not(windows))]
    {
        let pid = std::process::id().to_string();
        let output = std::process::Command::new("ps")
            .args(["-o", "rss=", "-p", &pid])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let kb: u64 = text.trim().parse().ok()?;
        Some(kb.saturating_mul(1024))
    }
}

fn current_footprint_bytes() -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("footprint")
            .arg(std::process::id().to_string())
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        parse_footprint_bytes(&String::from_utf8_lossy(&output.stdout))
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// Polls resident memory in the background while a model loads and runs and
/// remembers the peak. Stopping also takes a final macOS footprint reading
/// while the model is still loaded.
struct MemorySampler {
    stop: Arc<AtomicBool>,
    peak: Arc<Mutex<PeakMemory>>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl MemorySampler {
    fn start() -> Self {
        Self::start_with(current_footprint_bytes)
    }

    fn start_with(mut sample: impl FnMut() -> Option<u64> + Send + 'static) -> Self {
        let peak = Arc::new(Mutex::new(PeakMemory {
            rss_bytes: current_rss_bytes(),
            footprint_bytes: None,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let thread_peak = Arc::clone(&peak);
        let thread_stop = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                let rss = current_rss_bytes();
                let footprint = sample();
                let mut guard = match thread_peak.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                guard.observe_rss(rss);
                guard.observe_footprint(footprint);
                drop(guard);
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        Self {
            stop,
            peak,
            handle: Some(handle),
        }
    }

    fn stop(mut self) -> PeakMemory {
        // Final readings while the model is still in memory.
        let footprint = current_footprint_bytes();
        let rss = current_rss_bytes();
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        let mut guard = match self.peak.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.observe_rss(rss);
        guard.observe_footprint(footprint);
        *guard
    }
}

// ---------------------------------------------------------------------------
// Samples and model folders

#[derive(Debug, Deserialize)]
struct GroundTruth {
    #[serde(default)]
    text: String,
    #[serde(default)]
    words: Vec<GroundTruthWord>,
}

#[derive(Debug, Deserialize)]
struct GroundTruthWord {
    #[serde(default)]
    text: String,
    #[serde(default)]
    start_ms: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct BenchSample {
    id: String,
    wav_path: PathBuf,
    ground: std::sync::Arc<GroundTruth>,
}

fn read_ground_truth(path: &Path) -> Result<GroundTruth, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Why `dir` cannot be measured as-is, when it holds one sample file but
/// not the other: a plain sentence naming the missing file.
fn incomplete_sample_problem(dir: &Path) -> Option<String> {
    let has_wav = dir.join("spliced.wav").is_file();
    let has_truth = dir.join("ground_truth.json").is_file();
    match (has_wav, has_truth) {
        (true, false) => Some(format!(
            "sample folder {} is incomplete: it has spliced.wav but no ground_truth.json",
            dir.display()
        )),
        (false, true) => Some(format!(
            "sample folder {} is incomplete: it has ground_truth.json but no spliced.wav",
            dir.display()
        )),
        (true, true) | (false, false) => None,
    }
}

/// Every sample under `samples_dir`: either the folder itself (it holds
/// `spliced.wav` and `ground_truth.json`) or each subfolder that does,
/// sorted by name. A folder holding only one of the two files is an error
/// naming the missing file, never a silent skip: measuring the remaining
/// samples would pass while the missing one hides a regression.
///
/// # Errors
/// A plain sentence when no usable sample is found, or when a sample
/// folder is incomplete.
pub fn load_samples(samples_dir: &Path) -> Result<Vec<BenchSample>, String> {
    let mut found = Vec::new();
    let direct = (
        samples_dir.join("spliced.wav"),
        samples_dir.join("ground_truth.json"),
    );
    if direct.0.is_file() && direct.1.is_file() {
        let id = samples_dir.file_name().map_or_else(
            || "sample".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        found.push(BenchSample {
            id,
            wav_path: direct.0,
            ground: std::sync::Arc::new(read_ground_truth(&direct.1)?),
        });
        return Ok(found);
    }
    if let Some(problem) = incomplete_sample_problem(samples_dir) {
        return Err(problem);
    }
    let entries =
        std::fs::read_dir(samples_dir).map_err(|e| format!("{}: {e}", samples_dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", samples_dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            if let Some(problem) = incomplete_sample_problem(&path) {
                problems.push(problem);
            } else if path.join("spliced.wav").is_file() && path.join("ground_truth.json").is_file()
            {
                paths.push(path);
            }
        }
    }
    if !problems.is_empty() {
        problems.sort();
        return Err(problems.join("; "));
    }
    paths.sort();
    for path in paths {
        let id = path.file_name().map_or_else(
            || "sample".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        found.push(BenchSample {
            id,
            wav_path: path.join("spliced.wav"),
            ground: std::sync::Arc::new(read_ground_truth(&path.join("ground_truth.json"))?),
        });
    }
    if found.is_empty() {
        return Err(format!(
            "no samples (a spliced.wav and ground_truth.json) found in {}",
            samples_dir.display()
        ));
    }
    Ok(found)
}

fn looks_like_model_dir(dir: &Path, bench_id: &str) -> bool {
    if bench_id == "kokoro" {
        dir.join(coursecraft_kokoro::WEIGHTS_FILE).is_file()
            && dir.join(coursecraft_kokoro::CONFIG_FILE).is_file()
    } else {
        dir.join("model.safetensors").is_file()
    }
}

/// Where a bench model's files are expected, in the order they are tried.
fn model_dir_candidates(models_dir: &Path, bench_id: &str) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let mut push = |path: PathBuf| {
        if !candidates.contains(&path) {
            candidates.push(path);
        }
    };
    match bench_id {
        "kokoro" => {
            push(models_dir.join("kokoro-82m"));
            push(models_dir.join("kokoro"));
            push(models_dir.to_path_buf());
        }
        "parakeet" => {
            for name in ["parakeet-tdt-0.6b-v2-mlx", "parakeet-tdt-0.6b-v2"] {
                push(models_dir.join("stt").join(name));
                push(models_dir.join(name));
            }
        }
        "aligner" => {
            push(models_dir.join("stt").join("wav2vec2-base-960h"));
            push(models_dir.join("wav2vec2-base-960h"));
        }
        "cohere-nano" => {
            push(models_dir.join("stt").join("cohere-transcribe-2-nano"));
            push(models_dir.join("cohere-transcribe-2-nano"));
        }
        "cohere-full" => {
            push(models_dir.join("stt").join("cohere-transcribe-2"));
            push(models_dir.join("cohere-transcribe-2"));
        }
        other => {
            // Whisper sizes: the folder is the registry slug.
            push(models_dir.join("stt").join(other));
            push(models_dir.join(other));
        }
    }
    candidates
}

/// The first candidate folder that holds the model's files, if any.
#[must_use]
pub fn resolve_model_dir(models_dir: &Path, bench_id: &str) -> Option<PathBuf> {
    model_dir_candidates(models_dir, bench_id)
        .into_iter()
        .find(|dir| looks_like_model_dir(dir, bench_id))
}

// ---------------------------------------------------------------------------
// Report shapes

#[derive(Debug, Serialize)]
pub struct BenchReport {
    pub schema_version: u32,
    pub device_requested: String,
    pub repeats: u32,
    pub models_dir: String,
    pub samples_dir: String,
    pub results: Vec<ModelBenchResult>,
}

#[derive(Debug, Serialize)]
pub struct ModelBenchResult {
    pub model: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak_rss_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak_footprint_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub samples: Vec<SampleBenchResult>,
    // Kokoro only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub median_run_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub real_time_factor: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_samples: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_secs: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_to_first_audio_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_max_abs_diff: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_mean_abs_diff: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_samples: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_length_matches: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wav_out: Option<String>,
}

impl ModelBenchResult {
    fn failed(model: &str, kind: &str, error: String) -> Self {
        Self {
            model: model.to_owned(),
            kind: kind.to_owned(),
            device: None,
            status: "failed".to_owned(),
            error: Some(error),
            load_ms: None,
            peak_rss_bytes: None,
            peak_footprint_bytes: None,
            samples: Vec::new(),
            median_run_ms: None,
            real_time_factor: None,
            audio_samples: None,
            audio_secs: None,
            rms: None,
            time_to_first_audio_ms: None,
            reference_max_abs_diff: None,
            reference_mean_abs_diff: None,
            reference_samples: None,
            reference_length_matches: None,
            wav_out: None,
        }
    }

    fn ok(model: &str, kind: &str, device: &str) -> Self {
        let mut result = Self::failed(model, kind, String::new());
        result.error = None;
        result.status = "ok".to_owned();
        result.device = Some(device.to_owned());
        result
    }
}

#[derive(Debug, Serialize)]
pub struct SampleBenchResult {
    pub sample: String,
    pub audio_secs: f64,
    pub median_run_ms: f64,
    pub real_time_factor: f64,
    pub runs_ms: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word_error_rate: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub median_onset_error_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub p95_onset_error_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_words: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hypothesis_words: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normalized_tokens: Option<Vec<String>>,
}

/// One model as plain text for the terminal.
#[must_use]
pub fn format_result(result: &ModelBenchResult) -> String {
    let mut lines = Vec::new();
    if result.status != "ok" {
        let reason = result
            .error
            .clone()
            .unwrap_or_else(|| "unknown error".to_owned());
        lines.push(format!("{}: failed: {reason}", result.model));
        return lines.join("\n");
    }
    let device = result.device.as_deref().unwrap_or("?");
    let load = result.load_ms.unwrap_or(0.0);
    let rss = result.peak_rss_bytes.map_or_else(
        || "rss not measured".to_owned(),
        |b| format!("rss {:.1} MiB", b as f64 / 1_048_576.0),
    );
    let footprint = result.peak_footprint_bytes.map_or_else(
        || "footprint not measured".to_owned(),
        |b| format!("footprint {:.1} MiB", b as f64 / 1_048_576.0),
    );
    lines.push(format!(
        "{} ({}, {}): load {load:.0} ms, peak {rss}, {footprint}",
        result.model, result.kind, device
    ));
    for sample in &result.samples {
        let wer = sample
            .word_error_rate
            .map_or_else(|| "wer n/a".to_owned(), |v| format!("wer {v:.4}"));
        let onset = match (sample.median_onset_error_ms, sample.p95_onset_error_ms) {
            (Some(median), Some(p95)) => format!("onset median {median:.1} ms, p95 {p95:.1} ms"),
            _ => "onset n/a".to_owned(),
        };
        lines.push(format!(
            "  {}: {:.2}s audio, run median {:.0} ms, rtf {:.3}, {wer}, {onset}",
            sample.sample, sample.audio_secs, sample.median_run_ms, sample.real_time_factor
        ));
    }
    if result.kind == "kokoro" {
        lines.push(format!(
            "  audio: {} samples ({:.2}s), rms {:.4}, time to first audio {:.0} ms, run median {:.0} ms, rtf {:.3}",
            result.audio_samples.unwrap_or(0),
            result.audio_secs.unwrap_or(0.0),
            result.rms.unwrap_or(0.0),
            result.time_to_first_audio_ms.unwrap_or(0.0),
            result.median_run_ms.unwrap_or(0.0),
            result.real_time_factor.unwrap_or(0.0),
        ));
        if let (Some(max), Some(mean)) = (
            result.reference_max_abs_diff,
            result.reference_mean_abs_diff,
        ) {
            lines.push(format!(
                "  vs reference: max abs diff {max:.6}, mean abs diff {mean:.6}"
            ));
        }
    }
    lines.join("\n")
}

// ---------------------------------------------------------------------------
// Runners

fn decode_sample_audio(sample: &BenchSample) -> Result<Vec<f32>, String> {
    let bytes = std::fs::read(&sample.wav_path)
        .map_err(|e| format!("{}: {e}", sample.wav_path.display()))?;
    coursecraft_transcribe::audio::decode_to_16k_mono(&bytes, Some("wav"))
        .map_err(|e| e.to_string())
}

struct Quality {
    tokens: Option<Vec<String>>,
    wer: Option<f64>,
    median_onset: Option<f64>,
    p95_onset: Option<f64>,
}

fn quality_for(
    ground: &GroundTruth,
    words: &[(String, u64)],
    with_text: bool,
) -> Result<Quality, String> {
    let reference: Vec<(String, u64)> = ground
        .words
        .iter()
        .map(|w| (w.text.clone(), w.start_ms))
        .collect();
    let errors = onset_errors(&reference, words)?;
    let (wer, tokens) = if with_text {
        let hyp: Vec<String> = words.iter().map(|(text, _)| text.clone()).collect();
        let reference_texts: Vec<String> = reference.iter().map(|(text, _)| text.clone()).collect();
        (
            Some(word_error_rate(&reference_texts, &hyp)),
            Some(normalized_words(&hyp)),
        )
    } else {
        (None, None)
    };
    Ok(Quality {
        tokens,
        wer,
        median_onset: median_f64(&errors),
        p95_onset: percentile95(&errors),
    })
}

fn bench_transcriber(
    bench_id: &str,
    models_dir: &Path,
    samples: &[BenchSample],
    use_metal: bool,
    device_label: &str,
    repeats: u32,
    overlap_secs: u32,
) -> ModelBenchResult {
    let kind = "transcriber";
    let Some(model_id) = registry_id(bench_id) else {
        return ModelBenchResult::failed(bench_id, kind, "not a transcription model".to_owned());
    };
    let Some(model_dir) = resolve_model_dir(models_dir, bench_id) else {
        return ModelBenchResult::failed(bench_id, kind, model_not_found(models_dir, bench_id));
    };
    // Decode once per sample, outside the timed runs.
    let mut decoded: Vec<Vec<f32>> = Vec::new();
    for sample in samples {
        match decode_sample_audio(sample) {
            Ok(audio) => decoded.push(audio),
            Err(e) => return ModelBenchResult::failed(bench_id, kind, e),
        }
    }
    let sampler = MemorySampler::start();
    let started = Instant::now();
    let transcriber =
        match coursecraft_transcribe::load_transcriber_strict(model_id, &model_dir, use_metal) {
            Ok(transcriber) => transcriber,
            Err(e) => {
                let peak = sampler.stop();
                let mut failed = ModelBenchResult::failed(bench_id, kind, e.to_string());
                failed.peak_rss_bytes = peak.rss_bytes;
                failed.peak_footprint_bytes = peak.footprint_bytes;
                return failed;
            }
        };
    let load_ms = started.elapsed().as_secs_f64() * 1000.0;
    let options = coursecraft_transcribe::TranscribeOptions {
        language: Some("en".to_owned()),
        chunk_secs: 30,
        overlap_secs,
        ..coursecraft_transcribe::TranscribeOptions::default()
    };
    let cancel = AtomicBool::new(false);
    let mut sample_results: Vec<SampleBenchResult> = Vec::new();
    let mut failure: Option<String> = None;
    for (sample, audio) in samples.iter().zip(decoded.iter()) {
        // One warm-up run, then the measured repeats.
        let run_once = |transcriber: &dyn coursecraft_transcribe::Transcriber| {
            coursecraft_transcribe::transcribe_samples(
                audio,
                Some(transcriber),
                None,
                &options,
                &cancel,
                &mut |_, _| {},
            )
            .map_err(|e| e.to_string())
        };
        if let Err(e) = run_once(transcriber.as_ref()) {
            failure = Some(e);
            break;
        }
        let mut runs_ms = Vec::new();
        let mut last_words: Vec<(String, u64)> = Vec::new();
        for _ in 0..repeats {
            let run_started = Instant::now();
            match run_once(transcriber.as_ref()) {
                Ok(transcript) => {
                    runs_ms.push(run_started.elapsed().as_secs_f64() * 1000.0);
                    last_words = transcript
                        .words
                        .iter()
                        .map(|w| (w.text.clone(), w.start_ms))
                        .collect();
                }
                Err(e) => {
                    failure = Some(e);
                    break;
                }
            }
        }
        if failure.is_some() {
            break;
        }
        let audio_secs = audio.len() as f64 / f64::from(coursecraft_transcribe::SAMPLE_RATE);
        let median_ms = median_f64(&runs_ms).unwrap_or(0.0);
        let quality = match quality_for(&sample.ground, &last_words, true) {
            Ok(quality) => quality,
            Err(error) => {
                failure = Some(error);
                break;
            }
        };
        sample_results.push(SampleBenchResult {
            sample: sample.id.clone(),
            audio_secs,
            median_run_ms: median_ms,
            real_time_factor: if audio_secs > 0.0 {
                (median_ms / 1000.0) / audio_secs
            } else {
                0.0
            },
            runs_ms,
            normalized_tokens: quality.tokens,
            word_error_rate: quality.wer,
            median_onset_error_ms: quality.median_onset,
            p95_onset_error_ms: quality.p95_onset,
            reference_words: Some(sample.ground.words.len()),
            hypothesis_words: Some(last_words.len()),
        });
    }
    let peak = sampler.stop();
    drop(transcriber);
    if let Some(error) = failure {
        let mut failed = ModelBenchResult::failed(bench_id, kind, error);
        failed.peak_rss_bytes = peak.rss_bytes;
        failed.peak_footprint_bytes = peak.footprint_bytes;
        failed.load_ms = Some(load_ms);
        return failed;
    }
    let mut result = ModelBenchResult::ok(bench_id, kind, device_label);
    result.load_ms = Some(load_ms);
    result.peak_rss_bytes = peak.rss_bytes;
    result.peak_footprint_bytes = peak.footprint_bytes;
    result.samples = sample_results;
    result
}

fn bench_aligner(
    models_dir: &Path,
    samples: &[BenchSample],
    use_metal: bool,
    device_label: &str,
    repeats: u32,
) -> ModelBenchResult {
    let bench_id = "aligner";
    let kind = "aligner";
    let Some(model_dir) = resolve_model_dir(models_dir, bench_id) else {
        return ModelBenchResult::failed(bench_id, kind, model_not_found(models_dir, bench_id));
    };
    let mut decoded: Vec<Vec<f32>> = Vec::new();
    for sample in samples {
        match decode_sample_audio(sample) {
            Ok(audio) => decoded.push(audio),
            Err(e) => return ModelBenchResult::failed(bench_id, kind, e),
        }
    }
    let sampler = MemorySampler::start();
    let started = Instant::now();
    let aligner = match coursecraft_transcribe::load_aligner_strict(&model_dir, use_metal) {
        Ok(aligner) => aligner,
        Err(e) => {
            let peak = sampler.stop();
            let mut failed = ModelBenchResult::failed(bench_id, kind, e.to_string());
            failed.peak_rss_bytes = peak.rss_bytes;
            failed.peak_footprint_bytes = peak.footprint_bytes;
            return failed;
        }
    };
    let load_ms = started.elapsed().as_secs_f64() * 1000.0;
    let cancel = AtomicBool::new(false);
    let mut sample_results: Vec<SampleBenchResult> = Vec::new();
    let mut failure: Option<String> = None;
    for (sample, audio) in samples.iter().zip(decoded.iter()) {
        let words: Vec<String> = sample.ground.words.iter().map(|w| w.text.clone()).collect();
        // One warm-up run, then the measured repeats.
        if let Err(e) = aligner.align(audio, &words, &cancel) {
            failure = Some(e.to_string());
            break;
        }
        let mut runs_ms = Vec::new();
        let mut last_words: Vec<(String, u64)> = Vec::new();
        for _ in 0..repeats {
            let run_started = Instant::now();
            match aligner.align(audio, &words, &cancel) {
                Ok(aligned) => {
                    runs_ms.push(run_started.elapsed().as_secs_f64() * 1000.0);
                    last_words = aligned
                        .iter()
                        .map(|w| (w.text.clone(), w.start_ms))
                        .collect();
                }
                Err(e) => {
                    failure = Some(e.to_string());
                    break;
                }
            }
        }
        if failure.is_some() {
            break;
        }
        let audio_secs = audio.len() as f64 / f64::from(coursecraft_transcribe::SAMPLE_RATE);
        let median_ms = median_f64(&runs_ms).unwrap_or(0.0);
        let quality = match quality_for(&sample.ground, &last_words, false) {
            Ok(quality) => quality,
            Err(error) => {
                failure = Some(error);
                break;
            }
        };
        sample_results.push(SampleBenchResult {
            sample: sample.id.clone(),
            audio_secs,
            median_run_ms: median_ms,
            real_time_factor: if audio_secs > 0.0 {
                (median_ms / 1000.0) / audio_secs
            } else {
                0.0
            },
            runs_ms,
            normalized_tokens: quality.tokens,
            word_error_rate: quality.wer,
            median_onset_error_ms: quality.median_onset,
            p95_onset_error_ms: quality.p95_onset,
            reference_words: Some(sample.ground.words.len()),
            hypothesis_words: Some(last_words.len()),
        });
    }
    let peak = sampler.stop();
    drop(aligner);
    if let Some(error) = failure {
        let mut failed = ModelBenchResult::failed(bench_id, kind, error);
        failed.peak_rss_bytes = peak.rss_bytes;
        failed.peak_footprint_bytes = peak.footprint_bytes;
        failed.load_ms = Some(load_ms);
        return failed;
    }
    let mut result = ModelBenchResult::ok(bench_id, kind, device_label);
    result.load_ms = Some(load_ms);
    result.peak_rss_bytes = peak.rss_bytes;
    result.peak_footprint_bytes = peak.footprint_bytes;
    result.samples = sample_results;
    result
}

fn kokoro_text(dir: &Path) -> Result<String, String> {
    let mut texts = Vec::new();
    for id in ["A", "B", "C"] {
        let ground = read_ground_truth(&dir.join(id).join("ground_truth.json"))?;
        let text = ground.text.trim();
        if text.is_empty() {
            return Err(format!("Sample {id} has no narration text."));
        }
        texts.push(text.to_owned());
    }
    Ok(texts.join(" "))
}

/// Whether `a` and `b` name the same file: the same resolved path (the
/// parent folder resolved, so symlinks and `..` agree even for a file that
/// does not exist yet), or the same existing file under another name.
fn same_named_file(a: &Path, b: &Path) -> bool {
    if crate::resolve_for_compare(a) == crate::resolve_for_compare(b) {
        return true;
    }
    same_existing_file(a, b)
}

fn same_existing_file(a: &Path, b: &Path) -> bool {
    // The publish crate's shared identity check: device+inode on Unix,
    // volume+file index (via `same-file`) on Windows, so a hard link is
    // the same file on every platform.
    coursecraft_publish::same_file_identity(a, b)
}

/// Every regular file (including linked files) under `dir`, following
/// linked folders at most once per canonical directory so cycles never loop.
fn collect_files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut visited: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    if let Ok(canon) = std::fs::canonicalize(dir) {
        visited.insert(canon);
    }
    let mut pending: Vec<(PathBuf, usize)> = vec![(dir.to_path_buf(), 0)];
    while let Some((current, depth)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_file() || (kind.is_symlink() && path.is_file()) {
                out.push(path);
            } else if depth < 16 && (kind.is_dir() || (kind.is_symlink() && path.is_dir())) {
                if kind.is_symlink() {
                    if let Ok(canon) = std::fs::canonicalize(&path)
                        && visited.insert(canon)
                    {
                        pending.push((path, depth + 1));
                    }
                } else {
                    if let Ok(canon) = std::fs::canonicalize(&path) {
                        visited.insert(canon);
                    }
                    pending.push((path, depth + 1));
                }
            }
        }
    }
}

/// The two files that make a sample folder a sample, for the folder itself
/// and each folder (including linked folders, matching `load_samples`)
/// inside it.
fn sample_input_files(samples_dir: &Path) -> Vec<PathBuf> {
    let mut folders = vec![samples_dir.to_path_buf()];
    if let Ok(entries) = std::fs::read_dir(samples_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            }
        }
    }
    folders
        .iter()
        .flat_map(|dir| [dir.join("spliced.wav"), dir.join("ground_truth.json")])
        .collect()
}

/// Checks every output path before any model work: an output must not be a
/// folder, must not be `--json` and `--wav-out` at once, and must not be
/// any input the run reads — the reference WAV, a sample's WAV or ground
/// truth, or a model file. Paths are compared resolved, so a linked or
/// `..` spelling of an input is still refused.
///
/// # Errors
/// A plain sentence naming the offending output path.
pub fn validate_bench_outputs(
    args: &BenchSpeechArgs,
    models_dir: &Path,
    samples_dir: &Path,
) -> Result<(), String> {
    let outputs: Vec<(&str, &Path)> = [
        args.json.as_deref().map(|path| ("--json", path)),
        args.wav_out.as_deref().map(|path| ("--wav-out", path)),
    ]
    .into_iter()
    .flatten()
    .collect();
    for (label, path) in &outputs {
        if path.is_dir() {
            return Err(format!(
                "{label} {} is a folder; choose a file path",
                path.display()
            ));
        }
        for ancestor in path.ancestors().skip(1) {
            if ancestor.as_os_str().is_empty() {
                continue;
            }
            if ancestor.symlink_metadata().is_ok() {
                if !ancestor.is_dir() {
                    return Err(format!(
                        "{label} {}: {} is not a folder",
                        path.display(),
                        ancestor.display()
                    ));
                }
                break;
            }
        }
    }
    if let (Some(json), Some(wav_out)) = (&args.json, &args.wav_out)
        && same_named_file(json, wav_out)
    {
        return Err(format!(
            "--json and --wav-out are the same file ({}); choose two different paths",
            json.display()
        ));
    }
    let mut inputs: Vec<PathBuf> = Vec::new();
    if let Some(reference) = &args.reference {
        inputs.push(reference.clone());
    }
    inputs.extend(sample_input_files(samples_dir));
    collect_files_under(models_dir, &mut inputs);
    for (label, path) in &outputs {
        for input in &inputs {
            if same_named_file(path, input) {
                return Err(format!(
                    "{label} {} is the same file as the input {}; choose another path",
                    path.display(),
                    input.display()
                ));
            }
        }
    }
    Ok(())
}

fn bench_kokoro(
    args: &BenchSpeechArgs,
    models_dir: &Path,
    samples_dir: &Path,
    use_metal: bool,
    device_label: &str,
) -> ModelBenchResult {
    let bench_id = "kokoro";
    let kind = "kokoro";
    let Some(model_dir) = resolve_model_dir(models_dir, bench_id) else {
        return ModelBenchResult::failed(bench_id, kind, model_not_found(models_dir, bench_id));
    };
    let text = match kokoro_text(samples_dir) {
        Ok(text) => text,
        Err(error) => return ModelBenchResult::failed(bench_id, kind, error),
    };
    let reference = match &args.reference {
        Some(path) => {
            let bytes = match std::fs::read(path) {
                Ok(bytes) => bytes,
                Err(e) => {
                    return ModelBenchResult::failed(
                        bench_id,
                        kind,
                        format!("{}: {e}", path.display()),
                    );
                }
            };
            match kokoro_reference_samples(&bytes) {
                Ok(samples) => Some(samples),
                Err(e) => return ModelBenchResult::failed(bench_id, kind, e),
            }
        }
        None => None,
    };
    let sampler = MemorySampler::start();
    let started = Instant::now();
    let kokoro = match coursecraft_kokoro::Kokoro::load_strict(&model_dir, use_metal) {
        Ok(kokoro) => kokoro,
        Err(e) => {
            let peak = sampler.stop();
            let mut failed = ModelBenchResult::failed(bench_id, kind, e.to_string());
            failed.peak_rss_bytes = peak.rss_bytes;
            failed.peak_footprint_bytes = peak.footprint_bytes;
            return failed;
        }
    };
    let load_ms = started.elapsed().as_secs_f64() * 1000.0;
    let cancel = AtomicBool::new(false);
    let synthesize = |on_chunk: &mut dyn FnMut(&coursecraft_kokoro::ChunkAudio)| {
        kokoro
            .synthesize_deterministic_streaming_with_progress(
                &text,
                "af_heart",
                1.0,
                &cancel,
                &mut |_, _| {},
                on_chunk,
            )
            .map_err(|e| e.to_string())
    };
    // One warm-up run, then the measured repeats.
    let mut failure: Option<String> = None;
    if let Err(e) = synthesize(&mut |_| {}) {
        failure = Some(e);
    }
    let mut runs_ms = Vec::new();
    let mut first_audio_ms: Vec<f64> = Vec::new();
    let mut last_samples: Vec<f32> = Vec::new();
    if failure.is_none() {
        for _ in 0..args.repeats {
            let run_started = Instant::now();
            let mut first: Option<f64> = None;
            let mut on_chunk = |_: &coursecraft_kokoro::ChunkAudio| {
                if first.is_none() {
                    first = Some(run_started.elapsed().as_secs_f64() * 1000.0);
                }
            };
            match synthesize(&mut on_chunk) {
                Ok(samples) => {
                    runs_ms.push(run_started.elapsed().as_secs_f64() * 1000.0);
                    if let Some(at) = first {
                        first_audio_ms.push(at);
                    }
                    last_samples = samples;
                }
                Err(e) => {
                    failure = Some(e);
                    break;
                }
            }
        }
    }
    let peak = sampler.stop();
    drop(kokoro);
    if let Some(error) = failure {
        let mut failed = ModelBenchResult::failed(bench_id, kind, error);
        failed.peak_rss_bytes = peak.rss_bytes;
        failed.peak_footprint_bytes = peak.footprint_bytes;
        failed.load_ms = Some(load_ms);
        return failed;
    }
    let audio_secs = last_samples.len() as f64 / f64::from(coursecraft_kokoro::SAMPLE_RATE);
    let median_ms = median_f64(&runs_ms).unwrap_or(0.0);
    let mut result = ModelBenchResult::ok(bench_id, kind, device_label);
    result.load_ms = Some(load_ms);
    result.peak_rss_bytes = peak.rss_bytes;
    result.peak_footprint_bytes = peak.footprint_bytes;
    result.median_run_ms = Some(median_ms);
    result.real_time_factor = Some(if audio_secs > 0.0 {
        (median_ms / 1000.0) / audio_secs
    } else {
        0.0
    });
    result.audio_samples = Some(last_samples.len());
    result.audio_secs = Some(audio_secs);
    result.rms = Some(rms(&last_samples));
    result.time_to_first_audio_ms = median_f64(&first_audio_ms);
    if let Some(reference) = &reference {
        result.reference_samples = Some(reference.len());
        result.reference_length_matches = Some(reference.len() == last_samples.len());
        if let Some((max, mean)) = signal_diff(reference, &last_samples) {
            result.reference_max_abs_diff = Some(max);
            result.reference_mean_abs_diff = Some(mean);
        }
    }
    if let Some(wav_out) = &args.wav_out {
        let bytes = coursecraft_kokoro::encode_wav(&last_samples, coursecraft_kokoro::SAMPLE_RATE);
        let write_result = (|| -> Result<(), String> {
            if let Some(parent) = wav_out.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("{}: {e}", parent.display()))?;
            }
            std::fs::write(wav_out, bytes).map_err(|e| format!("{}: {e}", wav_out.display()))
        })();
        if let Err(e) = write_result {
            let mut failed = ModelBenchResult::failed(bench_id, kind, e);
            failed.load_ms = Some(load_ms);
            failed.peak_rss_bytes = peak.rss_bytes;
            failed.peak_footprint_bytes = peak.footprint_bytes;
            return failed;
        }
        result.wav_out = Some(wav_out.display().to_string());
    }
    result
}

fn model_not_found(models_dir: &Path, bench_id: &str) -> String {
    format!(
        "model files not found under {} (expected a folder such as {})",
        models_dir.display(),
        bench_id
    )
}

// Each attempt owns its model, sampler, warm-up and timings.
fn measure_device(
    requested: BenchDevice,
    initial: (bool, &str),
    mut attempt: impl FnMut(bool, &str) -> ModelBenchResult,
) -> ModelBenchResult {
    let result = attempt(initial.0, initial.1);
    if requested == BenchDevice::Auto && initial.0 && result.status != "ok" {
        attempt(false, "cpu")
    } else {
        result
    }
}

fn run_batch(
    ids: &[String],
    device: BenchDevice,
    initial: Result<(bool, &'static str), String>,
    mut run: impl FnMut(&str, &str, bool, &str) -> ModelBenchResult,
) -> (Vec<ModelBenchResult>, ExitCode) {
    let mut results: Vec<ModelBenchResult> = Vec::new();
    let mut any_failed = false;
    for bench_id in ids {
        let kind = if bench_id == "kokoro" {
            "kokoro"
        } else if bench_id == "aligner" {
            "aligner"
        } else {
            "transcriber"
        };
        let result = match initial.clone() {
            Err(e) => ModelBenchResult::failed(bench_id, kind, e),
            Ok(initial) => measure_device(device, initial, |use_metal, device_label| {
                run(bench_id, kind, use_metal, device_label)
            }),
        };
        if result.status != "ok" {
            any_failed = true;
        }
        println!("{}", format_result(&result));
        results.push(result);
    }
    let status = if any_failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    };
    (results, status)
}

/// Runs the benchmark for every requested model. A model that fails is
/// reported and the rest still run; the exit code is 1 when any model failed.
///
/// # Errors
/// A plain sentence for argument problems (unknown model, bad repeats) and
/// for failing to write the JSON report.
pub fn run_bench_speech(args: &BenchSpeechArgs) -> Result<ExitCode, String> {
    if args.repeats == 0 {
        return Err("--repeats must be at least 1".to_owned());
    }
    if args.repeats > MAX_BENCH_REPEATS {
        return Err(format!(
            "--repeats must be at most {MAX_BENCH_REPEATS} ({} given)",
            args.repeats
        ));
    }
    let ids = bench_model_ids(&args.model)?;
    let models_dir = args.models_dir.clone().unwrap_or_else(default_models_dir);
    let samples_dir = args
        .samples
        .clone()
        .unwrap_or_else(|| models_dir.join("samples"));
    // Bad output paths are refused before any model work, not after it.
    validate_bench_outputs(args, &models_dir, &samples_dir)?;
    let samples = load_samples(&samples_dir);
    let (sample_list, samples_error): (Vec<BenchSample>, Option<String>) = match &samples {
        Ok(list) => (list.clone(), None),
        Err(e) => (Vec::new(), Some(e.clone())),
    };
    let (results, status) = run_batch(
        &ids,
        args.device,
        resolve_device(args.device),
        |bench_id, kind, use_metal, device_label| {
            if bench_id == "kokoro" {
                bench_kokoro(args, &models_dir, &samples_dir, use_metal, device_label)
            } else if resolve_model_dir(&models_dir, bench_id).is_none() {
                // A missing model is reported before missing samples.
                ModelBenchResult::failed(bench_id, kind, model_not_found(&models_dir, bench_id))
            } else if let Some(error) = &samples_error {
                ModelBenchResult::failed(bench_id, kind, error.clone())
            } else if bench_id == "aligner" {
                bench_aligner(
                    &models_dir,
                    &sample_list,
                    use_metal,
                    device_label,
                    args.repeats,
                )
            } else {
                bench_transcriber(
                    bench_id,
                    &models_dir,
                    &sample_list,
                    use_metal,
                    device_label,
                    args.repeats,
                    args.overlap_secs,
                )
            }
        },
    );
    if let Some(json_path) = &args.json {
        let report = BenchReport {
            schema_version: 1,
            device_requested: args.device.as_str().to_owned(),
            repeats: args.repeats,
            models_dir: models_dir.display().to_string(),
            samples_dir: samples_dir.display().to_string(),
            results,
        };
        let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
        if let Some(parent) = json_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(json_path, format!("{text}\n"))
            .map_err(|e| format!("{}: {e}", json_path.display()))?;
        println!("Wrote bench-speech report to {}", json_path.display());
    }
    Ok(status)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod regression {
    use super::*;

    // s1 recorded onset scores but no tokens. Token references below come
    // from the pre-s6 Base CPU and pre-s7 Full Metal reports respectively.
    fn check_unassisted(model: &str, device: &str, expected: [(&str, f64, f64, &str); 3]) {
        let root = default_models_dir();
        let samples = load_samples(&root.join("samples")).unwrap();
        let result = bench_transcriber(model, &root, &samples, device == "metal", device, 1, 0);
        eprintln!("{}", serde_json::to_string_pretty(&result).unwrap());
        assert_eq!(result.status, "ok");
        assert_eq!(result.samples.len(), 3);
        for (name, median, p95, text) in expected {
            let row = result.samples.iter().find(|s| s.sample == name).unwrap();
            let actual = row.normalized_tokens.as_ref().unwrap().join(" ");
            if model == "cohere-full" && name == "A" {
                assert!(actual == text || actual == text.replace("coursecraft", "course craft"));
            } else {
                assert_eq!(actual, text);
            }
            if matches!(name, "B" | "C") {
                let wer = if name == "B" { 6.0 / 47.0 } else { 0.0 };
                assert!((row.word_error_rate.unwrap() - wer).abs() < 1e-6);
            }
            let delta = row.median_onset_error_ms.unwrap() - median;
            assert!(delta.abs() <= 5.0, "{name}");
            assert!(row.p95_onset_error_ms.unwrap() <= p95 + 5.0, "{name}");
        }
    }

    const SAMPLE_C: &str = "great question notice how the picture changes the moment the narrator \
                raises her voice that tiny emphasis tells learners exactly where to look \
                and it makes the whole example feel alive and memorable";

    #[test]
    #[ignore = "requires local speech checkpoints and samples A-C"]
    fn m107_s6_unassisted_base_cpu() {
        check_unassisted(
            "whisper-base-en",
            "cpu",
            [
                (
                    "A",
                    174.5,
                    723.0,
                    "welcome to course craft let's sing this slide to your narration",
                ),
                (
                    "B",
                    604.0,
                    1490.0,
                    "in this lesson we will inspect a course file the file contains 12 slides 3 \
                    videos and 1 quiz with 5 questions mr lee from the uk office sent the \
                    summary at noon p pay attention to slide 9 because it repeats the key idea \
                    from the introduction",
                ),
                ("C", 120.0, 540.0, SAMPLE_C),
            ],
        );
    }

    #[test]
    #[ignore = "requires Metal, local speech checkpoints and samples A-C"]
    fn m107_s7_unassisted_full_metal() {
        check_unassisted(
            "cohere-full",
            "metal",
            [
                (
                    "A",
                    16.5,
                    30.0,
                    "welcome to coursecraft let's sync this slide to your narration",
                ),
                (
                    "B",
                    17.0,
                    27.0,
                    "in this lesson we will inspect a course file the file contains 12 slides 3 \
                    videos and 1 quiz with 5 questions mr lee from the uk office sent the \
                    summary at noon pay attention to slide 9 9 because it repeats the key idea \
                    from the introduction",
                ),
                ("C", 18.0, 25.0, SAMPLE_C),
            ],
        );
    }

    #[test]
    fn strict_failure_continues_and_auto_restarts_on_cpu() {
        for id in ["whisper-tiny-en", "aligner", "kokoro"] {
            for phase in ["load", "warm-up", "repeat"] {
                for device in [BenchDevice::Metal, BenchDevice::Auto] {
                    let ids = [id.to_owned(), "next".to_owned()];
                    let mut attempts = Vec::new();
                    let (results, status) = run_batch(
                        &ids,
                        device,
                        Ok((true, "metal")),
                        |model, kind, metal, label| {
                            attempts.push(metal);
                            let mut result = ModelBenchResult::ok(model, kind, label);
                            for stage in ["load", "warm-up", "repeat"] {
                                if model == id && metal && stage == phase {
                                    return ModelBenchResult::failed(model, kind, stage.to_owned());
                                }
                            }
                            result.load_ms = Some(if metal { 1.0 } else { 2.0 });
                            result
                        },
                    );
                    let json = serde_json::to_value(results).unwrap();
                    assert_eq!(json[1]["status"], "ok");
                    if device == BenchDevice::Metal {
                        assert_eq!(status, ExitCode::FAILURE);
                        assert_eq!(json[0]["error"], phase);
                        assert_eq!(attempts, [true, true]);
                    } else {
                        assert_eq!(status, ExitCode::SUCCESS);
                        assert_eq!(json[0]["device"], "cpu");
                        assert_eq!(json[0]["load_ms"], 2.0);
                        assert_eq!(attempts, [true, false, true]);
                    }
                }
            }
        }
    }

    #[test]
    fn equal_scores_can_have_different_tokens() {
        let ground: GroundTruth =
            serde_json::from_str(r#"{"words":[{"text":"red"},{"text":"fox","start_ms":10}]}"#)
                .unwrap();
        let score = |word: &str| {
            quality_for(&ground, &[("Red".into(), 0), (word.into(), 10)], true).unwrap()
        };
        let (cat, dog) = (score("cat"), score("dog"));
        assert_eq!(cat.wer, Some(0.5));
        assert_eq!(dog.wer, cat.wer);
        assert_eq!(cat.median_onset, dog.median_onset);
        assert_ne!(cat.tokens, dog.tokens);
    }

    #[test]
    fn onset_budget_failure_is_local() {
        let words = vec![("word".to_owned(), 0); 8];
        let ids = ["aligner".into(), "next".into()];
        let (results, status) = run_batch(
            &ids,
            BenchDevice::Cpu,
            Ok((false, "cpu")),
            |id, kind, _, label| {
                let budget = if id == "aligner" { 80 } else { 81 };
                match bounded_onsets(&words, &words, budget) {
                    Err(e) => ModelBenchResult::failed(id, kind, e),
                    Ok(_) => ModelBenchResult::ok(id, kind, label),
                }
            },
        );
        assert_eq!(status, ExitCode::FAILURE);
        assert_eq!(results[0].status, "failed");
        assert_eq!(results[1].status, "ok");
    }

    #[test]
    fn footprint_peak_includes_intermediate_samples() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut readings = [10, u64::MAX, 12].into_iter();
        let sampler = MemorySampler::start_with(move || {
            let value = readings.next()?;
            if value == 12 {
                let _ = tx.send(());
            }
            Some(value)
        });
        let received = rx.recv_timeout(Duration::from_secs(5));
        let peak = sampler.stop();
        received.unwrap();
        assert_eq!(peak.footprint_bytes, Some(u64::MAX));
    }

    #[test]
    fn kokoro_requires_exactly_the_three_fixed_texts_in_order() {
        let dir = std::env::temp_dir().join(format!("m107-abc-{}", std::process::id()));
        let write = |id: &str, json: &str| {
            std::fs::create_dir_all(dir.join(id)).unwrap();
            std::fs::write(dir.join(id).join("ground_truth.json"), json).unwrap();
        };
        for id in ["D", "C", "A"] {
            write(id, &format!(r#"{{"text":"{id}"}}"#));
        }
        assert!(kokoro_text(&dir).is_err());
        write("B", "{");
        assert!(kokoro_text(&dir).is_err());
        write("B", r#"{"text":"B"}"#);
        assert_eq!(kokoro_text(&dir).unwrap(), "A B C");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
