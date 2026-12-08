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
