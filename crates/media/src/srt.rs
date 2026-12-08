//! A hostile-input-safe SubRip (SRT) reader and WebVTT writer (L2).
//!
//! The model keeps WebVTT only, so the editor converts an SRT file through
//! [`parse_srt`], [`tidy_cues`] and [`to_webvtt`]. Limits are WebVTT's.

use crate::webvtt::{CaptionError, Cue, MAX_CUES, MAX_INPUT_BYTES, clean_cue_text};

#[cfg(test)]
mod tests;

/// Parse SRT bytes into cues sorted by start time.
///
/// Invalid UTF-8 is decoded lossily; a byte-order mark and CR, LF or CRLF line
/// ends are accepted. Cue numbers are optional, settings after the end time are
/// ignored, and a malformed cue is skipped.
///
/// # Errors
/// [`CaptionError::TooLarge`] above 2 MiB; [`CaptionError::NoCues`] when no cue
/// could be read.
pub fn parse_srt(bytes: &[u8]) -> Result<Vec<Cue>, CaptionError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(CaptionError::TooLarge { size: bytes.len() });
    }
    let decoded = String::from_utf8_lossy(bytes);
    let text = decoded.strip_prefix('\u{feff}').unwrap_or(&decoded);
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut cues = Vec::new();
    let mut block: Vec<&str> = Vec::new();
    for line in normalized.split('\n') {
        if line.trim().is_empty() {
            parse_block(&block, &mut cues);
            block.clear();
            if cues.len() >= MAX_CUES {
                break;
            }
        } else {
            block.push(line);
        }
    }
    parse_block(&block, &mut cues);
    if cues.is_empty() {
        return Err(CaptionError::NoCues);
    }
    cues.sort_by_key(|cue| cue.start_ms);
    Ok(cues)
}

/// Make cues playable: sort them, start a cue that overlaps the one before
/// when that one ends, drop a cue left empty or starting at or after
/// `media_end_ms`, and cut ends at `media_end_ms`.
pub fn tidy_cues(cues: &mut Vec<Cue>, media_end_ms: Option<u64>) {
    cues.sort_by_key(|cue| cue.start_ms);
    let mut kept: Vec<Cue> = Vec::with_capacity(cues.len());
    let mut previous_end = 0;
    for mut cue in cues.drain(..) {
        cue.start_ms = cue.start_ms.max(previous_end);
        if let Some(end) = media_end_ms {
            if cue.start_ms >= end {
                continue;
            }
            cue.end_ms = cue.end_ms.min(end);
        }
        if cue.end_ms <= cue.start_ms {
            continue;
        }
        previous_end = cue.end_ms;
        kept.push(cue);
    }
    *cues = kept;
}

/// Write cues as a WebVTT file.
#[must_use]
pub fn to_webvtt(cues: &[Cue]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for cue in cues {
        let Some(text) = format_cue_lines(&cue.text) else {
            continue;
        };
        out.push_str(&format!(
            "{} --> {}\n{text}\n\n",
            timestamp(cue.start_ms, '.'),
            timestamp(cue.end_ms, '.'),
        ));
    }
    out
}

/// Write cues as a 1-based SubRip (`.srt`) file.
///
/// Empty/blank cues and cues with `end_ms <= start_ms` are skipped.
#[must_use]
pub fn to_srt(cues: &[Cue]) -> String {
    let mut out = String::new();
    let mut index = 1_usize;
    for cue in cues {
        if cue.end_ms <= cue.start_ms {
            continue;
        }
        let Some(text) = format_cue_lines(&cue.text) else {
            continue;
        };
        out.push_str(&format!(
            "{index}\n{} --> {}\n{text}\n\n",
            timestamp(cue.start_ms, ','),
            timestamp(cue.end_ms, ','),
        ));
        index += 1;
    }
    out
}

fn format_cue_lines(raw: &str) -> Option<String> {
    let text: Vec<String> = raw
        .split('\n')
        .map(|line| line.trim_end_matches('\r'))
        .filter(|line| !line.trim().is_empty())
        .map(escape)
        .collect();
    (!text.is_empty()).then(|| text.join("\n"))
}

/// Escape the characters WebVTT/SRT cue text parsing reads as markup, so
/// decoded text survives a round-trip.
fn escape(line: &str) -> String {
    line.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn timestamp(ms: u64, millis_sep: char) -> String {
    let hours = ms / 3_600_000;
    let minutes = ms / 60_000 % 60;
    let seconds = ms / 1_000 % 60;
    format!(
        "{hours:02}:{minutes:02}:{seconds:02}{millis_sep}{:03}",
        ms % 1_000
    )
}

fn parse_block(block: &[&str], cues: &mut Vec<Cue>) {
    if cues.len() >= MAX_CUES {
        return;
    }
    let Some(index) = block.iter().take(2).position(|l| l.contains("-->")) else {
        return;
    };
    let Some(timing) = block.get(index) else {
        return;
    };
    let Some((start_ms, end_ms)) = parse_timing(timing) else {
        return;
    };
    if end_ms <= start_ms {
        return;
    }
    let Some(lines) = block.get(index + 1..) else {
        return;
    };
    let lines: Vec<String> = lines.iter().map(|l| strip_braces(l)).collect();
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let Some(text) = clean_cue_text(&refs) else {
        return;
    };
    cues.push(Cue {
        start_ms,
        end_ms,
        text,
    });
}

/// Remove `{...}` override tags such as `{\an8}`.
fn strip_braces(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('{') {
        out.push_str(rest.get(..open).unwrap_or_default());
        let after = rest.get(open..).unwrap_or_default();
        match after.find('}') {
            Some(close) => rest = after.get(close + 1..).unwrap_or_default(),
            None => {
                out.push_str(after);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn parse_timing(line: &str) -> Option<(u64, u64)> {
    let (start, rest) = line.split_once("-->")?;
    let end = rest.split_whitespace().next()?;
    Some((parse_timestamp(start.trim())?, parse_timestamp(end)?))
}

fn parse_timestamp(raw: &str) -> Option<u64> {
    let (clock, millis) = raw.split_once([',', '.'])?;
    if millis.is_empty() || millis.len() > 3 || !millis.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let scale = match millis.len() {
        1 => 100,
        2 => 10,
        _ => 1,
    };
    let millis = millis.parse::<u64>().ok()?.checked_mul(scale)?;
    let fields: Vec<&str> = clock.split(':').collect();
    let (hours, minutes, seconds) = match fields.as_slice() {
        [minutes, seconds] => (0, field(minutes)?, field(seconds)?),
        [hours, minutes, seconds] => (field(hours)?, field(minutes)?, field(seconds)?),
        _ => return None,
    };
    if minutes > 59 || seconds > 59 {
        return None;
    }
    hours
        .checked_mul(3_600_000)?
        .checked_add(minutes * 60_000)?
        .checked_add(seconds * 1_000)?
        .checked_add(millis)
}

fn field(raw: &str) -> Option<u64> {
    if raw.is_empty() || raw.len() > 9 || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse().ok()
}
